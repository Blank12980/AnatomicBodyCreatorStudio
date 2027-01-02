//! Post-skinning Catmull-Clark refinement. The physical mesh shares edge
//! stencils across UV islands while the render mesh keeps its separate UVs.
//! Compile connectivity once per asset and level, never per animation frame.
use super::{
    edge_key, recompute_welded_smooth_normals, CharacterLandmarks, EvaluatedVertex as Vertex,
    MeshDetailLevel, SculptedSubmesh, Vec3,
};
use std::{
    collections::{HashMap, HashSet},
    sync::OnceLock,
};

type Quad = [u32; 4];

#[derive(Clone, Debug, Default)]
pub(super) struct Surface {
    standard: OnceLock<Plan>,
    high: OnceLock<Plan>,
    close: OnceLock<Plan>,
    /// Narrow anatomical forms at the refined vertices of each level.
    relief: [OnceLock<Forms>; 3],
    /// The skin of a drawn face at each level, without the inside of the mouth.
    cut: [OnceLock<Cut>; 4],
}

#[derive(Clone, Debug)]
struct Forms {
    /// Height of the bones and of the muscles under each vertex.
    rise: Vec<[f32; 2]>,
    /// Vertices on a seam and the first one at the same point. Their normals
    /// differ, but the skin must stay closed.
    twins: Vec<[u32; 2]>,
}

/// Skin that ends where the lips meet.
#[derive(Clone, Debug)]
pub(super) struct Cut {
    pub(super) indices: Vec<u32>,
    /// The edge that is left around the mouth, in the order of the rim.
    pub(super) ring: Vec<u32>,
}

#[derive(Clone, Debug)]
struct Edge {
    ends: [u32; 2],
    faces: [u32; 2],
}

#[derive(Clone, Debug)]
struct Plan {
    faces: Vec<Quad>,
    edges: Vec<Edge>,
    // Compact, welded one-ring. Only interior vertices move.
    rings: Vec<[u32; 3]>,
    inv_degree: Vec<f32>,
    weld: Vec<u32>,
    count: u32,
    indices: Vec<u32>,
    /// The face each triangle was made from.
    source: Vec<u32>,
}

fn sides(q: Quad) -> [[u32; 2]; 4] {
    let [a, b, c, d] = q;
    [[a, b], [b, c], [c, d], [d, a]]
}

impl Plan {
    fn build(quads: &[Quad], groups: &[u32], count: u32, select: impl Fn(usize) -> bool) -> Self {
        let physical = |[a, b]: [u32; 2]| edge_key(groups[a as usize], groups[b as usize]);
        let split: HashSet<_> = quads
            .iter()
            .enumerate()
            .filter(|(i, _)| select(*i))
            .flat_map(|(_, &q)| sides(q).map(physical))
            .collect();
        let mut weld = groups.to_vec();
        let mut next = count;
        let mut faces = Vec::new();
        let mut parents = Vec::new();
        let mut indices = Vec::with_capacity(6 * quads.len() + 9 * split.len());
        let mut source = Vec::with_capacity(indices.capacity() / 3);
        let mut interior = vec![true; count as usize];
        let mut degree = vec![0usize; count as usize];
        let mut physical_edges = HashMap::with_capacity(split.len());
        let mut rings = Vec::new();
        // Store face centres first so all edges can use them without a second evaluation.
        for (parent, &q) in (0u32..).zip(quads) {
            let mask = sides(q).map(|s| split.contains(&physical(s)));
            if mask.contains(&false) {
                for id in q {
                    interior[groups[id as usize] as usize] = false;
                }
            }
            if !mask.contains(&true) {
                let [a, b, c, d] = q;
                indices.extend([a, b, c, a, c, d]);
                source.extend([parent; 2]);
                continue;
            }
            let centre = weld.len() as u32;
            weld.push(next);
            next += 1;
            faces.push(q);
            parents.push(parent);
            for [a, b] in sides(q) {
                let group = groups[a as usize];
                degree[group as usize] += 1;
                rings.push([group, centre, b]);
                if split.contains(&physical([a, b])) {
                    let incident =
                        physical_edges
                            .entry(physical([a, b]))
                            .or_insert(([centre; 2], 0, next));
                    if incident.1 == 0 {
                        next += 1;
                    }
                    incident.0[1] = centre;
                    incident.1 += 1;
                }
            }
        }
        let mut render_edges = HashMap::with_capacity(split.len());
        let mut edges = Vec::with_capacity(split.len());
        for (i, &q) in faces.iter().enumerate() {
            let centre = (groups.len() + i) as u32;
            let mid = sides(q).map(|[a, b]| {
                let &(mut faces, n, group) = physical_edges.get(&physical([a, b]))?;
                Some(*render_edges.entry(edge_key(a, b)).or_insert_with(|| {
                    if n != 2 {
                        // A true open boundary (e.g. a lip margin) stays on its chord.
                        interior[groups[a as usize] as usize] = false;
                        interior[groups[b as usize] as usize] = false;
                        faces = [a, b];
                    }
                    let id = weld.len() as u32;
                    weld.push(group);
                    edges.push(Edge {
                        ends: [a, b],
                        faces,
                    });
                    id
                }))
            });
            // A transition face fans to exactly the same midpoints as its
            // fully refined neighbours. There are no T-junctions at LOD changes.
            for j in 0..4 {
                if let Some(m) = mid[j] {
                    indices.extend([q[j], m, centre, m, q[(j + 1) % 4], centre]);
                    source.extend([parents[i]; 2]);
                } else {
                    indices.extend([q[j], q[(j + 1) % 4], centre]);
                    source.push(parents[i]);
                }
            }
        }
        let inv_degree = degree
            .iter()
            .zip(interior)
            .map(|(&n, closed)| {
                if closed && n >= 3 {
                    1.0 / n as f32
                } else {
                    0.0
                }
            })
            .collect();
        Self {
            faces,
            edges,
            rings,
            inv_degree,
            weld,
            count: next,
            indices,
            source,
        }
    }

    /// A closed line of edges with the new points between the old ones.
    fn line(&self, ring: &[u32]) -> Vec<u32> {
        let key = |a: u32, b: u32| edge_key(self.weld[a as usize], self.weld[b as usize]);
        let next = ring.iter().cycle().skip(1);
        let steps: HashMap<_, _> = ring
            .iter()
            .zip(next)
            .enumerate()
            .map(|(k, (&a, &b))| (key(a, b), k))
            .collect();
        let first = self.weld.len() - self.edges.len();
        let mut between = vec![None; ring.len()];
        for (i, edge) in self.edges.iter().enumerate() {
            if let Some(&k) = steps.get(&key(edge.ends[0], edge.ends[1])) {
                between[k] = Some((first + i) as u32);
            }
        }
        let pairs = ring.iter().zip(between);
        pairs
            .flat_map(|(&old, new)| std::iter::once(old).chain(new))
            .collect()
    }

    fn refine_mask(&self, mask: &mut Vec<f32>) {
        mask.reserve(self.weld.len() - mask.len());
        for q in &self.faces {
            mask.push(q.iter().map(|&i| mask[i as usize]).sum::<f32>() * 0.25);
        }
        for edge in &self.edges {
            let [a, b] = edge.ends;
            mask.push((mask[a as usize] + mask[b as usize]) * 0.5);
        }
    }

    fn apply(&self, verts: &mut Vec<Vertex>) {
        let base = verts.len();
        verts.reserve(self.weld.len() - base);
        for &[a, b, c, d] in &self.faces {
            let get = |i: u32| verts[i as usize];
            verts.push(midpoint(midpoint(get(a), get(c)), midpoint(get(b), get(d))));
        }
        for edge in &self.edges {
            let [a, b] = edge.ends.map(|i| verts[i as usize]);
            let [l, r] = edge.faces.map(|i| verts[i as usize].pos);
            let mut e = midpoint(a, b);
            e.pos = (a.pos + b.pos + l + r) * 0.25;
            verts.push(e);
        }
        let mut sum = vec![Vec3::ZERO; self.inv_degree.len()];
        for &[g, f, b] in &self.rings {
            sum[g as usize] += verts[f as usize].pos + verts[b as usize].pos;
        }
        for (v, &g) in verts[..base].iter_mut().zip(&self.weld) {
            let inv = self.inv_degree[g as usize];
            v.pos += (sum[g as usize] * inv - 2.0 * v.pos) * inv;
        }
    }
}

fn midpoint(a: Vertex, b: Vertex) -> Vertex {
    Vertex {
        pos: (a.pos + b.pos) * 0.5,
        uv: (a.uv + b.uv) * 0.5,
        color: std::array::from_fn(|i| (a.color[i] + b.color[i]) * 0.5),
        face_mask: (a.face_mask + b.face_mask) * 0.5,
        tension: (a.tension + b.tension) * 0.5,
        ..a
    }
}

/// Narrow forms of the body and how strongly bones and muscles show.
#[derive(Clone, Copy)]
pub(super) struct Relief<'a> {
    pub(super) canon: &'a super::canon::Canon,
    pub(super) strength: [f32; 2],
    /// Share of them that is left at every control vertex, all if empty.
    pub(super) calm: &'a [f32],
}

/// The control mesh at rest, ready to be refined like a posed one.
fn at_rest(body: &SculptedSubmesh) -> Vec<Vertex> {
    let still = |v: &super::SculptedVertex| Vertex {
        pos: v.pos,
        normal: v.normal,
        uv: v.uv,
        color: [1.0; 4],
        layer_id: 0.0,
        material_id: body.material_id,
        face_mask: 0.0,
        tension: 0.0,
        part_id: 0,
    };
    body.vertices.iter().map(still).collect()
}

impl Surface {
    /// The passes that lead from the control mesh to a level of detail.
    fn passes(
        &self,
        body: &SculptedSubmesh,
        lm: &CharacterLandmarks,
        detail: MeshDetailLevel,
    ) -> Vec<&Plan> {
        // Fix the region in bind space: a lifted arm must never change topology.
        let near = |i: usize| {
            body.quads[i].iter().any(|&v| {
                let p = body.vertices[v as usize].pos;
                p.y > lm.shoulder_y - 0.016 || p.x.abs() > lm.shoulder_x + 0.185 || p.y < 0.116
            })
        };
        let build = |select: &dyn Fn(usize) -> bool| {
            Plan::build(
                &body.quads,
                &body.seam_weld_groups,
                body.weld_group_count,
                select,
            )
        };
        let whole = || self.high.get_or_init(|| build(&|_| true));
        match detail {
            MeshDetailLevel::Draft => Vec::new(),
            MeshDetailLevel::Standard => vec![self.standard.get_or_init(|| build(&near))],
            MeshDetailLevel::High => vec![whole()],
            MeshDetailLevel::Ultra => {
                let plan = whole();
                let close = self.close.get_or_init(|| {
                    // Each pair of fan triangles in the full pass is half of
                    // two adjacent child quads. Group them around each old corner.
                    let quads: Vec<_> = plan
                        .indices
                        .chunks_exact(24)
                        .flat_map(|t| {
                            std::array::from_fn::<_, 4, _>(|i| {
                                [
                                    t[i * 6],
                                    t[i * 6 + 1],
                                    t[i * 6 + 2],
                                    t[((i + 3) % 4) * 6 + 1],
                                ]
                            })
                        })
                        .collect();
                    Plan::build(&quads, &plan.weld, plan.count, |i| near(i / 4))
                });
                vec![plan, close]
            }
        }
    }

    /// The skin of a drawn face. What lies behind the line between the lips
    /// takes part in the refinement but is not drawn.
    pub(super) fn cut(
        &self,
        body: &SculptedSubmesh,
        lm: &CharacterLandmarks,
        detail: MeshDetailLevel,
        rim: &super::couture::mouth::Rim,
    ) -> &Cut {
        self.cut[detail as usize].get_or_init(|| {
            let passes = self.passes(body, lm, detail);
            let mut ring = rim.ring.clone();
            for pass in &passes {
                ring = pass.line(&ring);
            }
            let hidden: Vec<_> = (0u32..)
                .zip(&body.quads)
                .map(|(face, _)| rim.hidden.contains(&face))
                .collect();
            let indices = Self::without(body, &passes, &hidden);
            Cut { indices, ring }
        })
    }

    /// Triangles of a level of detail without some faces of the control mesh.
    fn without(body: &SculptedSubmesh, passes: &[&Plan], hidden: &[bool]) -> Vec<u32> {
        let shown = |face: u32| !hidden[face as usize];
        match passes.last() {
            None => (0u32..)
                .zip(&body.quads)
                .filter(|(i, _)| shown(*i))
                .flat_map(|(_, &[a, b, c, d])| [a, b, c, a, c, d])
                .collect(),
            Some(last) => {
                // The second pass starts from the quarters of the first.
                let share = if passes.len() > 1 { 4 } else { 1 };
                last.indices
                    .chunks_exact(3)
                    .zip(&last.source)
                    .filter(|(_, &face)| shown(face / share))
                    .flat_map(|(t, _)| t.iter().copied())
                    .collect()
            }
        }
    }

    /// The skin that clothes leave open, given the faces of the control mesh
    /// below them.
    pub(super) fn open(
        &self,
        body: &SculptedSubmesh,
        lm: &CharacterLandmarks,
        detail: MeshDetailLevel,
        rim: Option<&super::couture::mouth::Rim>,
        covered: &[bool],
    ) -> Vec<u32> {
        let mut hidden = covered.to_vec();
        for &face in rim.into_iter().flat_map(|rim| &rim.hidden) {
            hidden[face as usize] = true;
        }
        Self::without(body, &self.passes(body, lm, detail), &hidden)
    }

    pub(super) fn refine(
        &self,
        verts: &mut Vec<Vertex>,
        body: &SculptedSubmesh,
        lm: &CharacterLandmarks,
        detail: MeshDetailLevel,
        relief: Relief,
        ears: Option<(
            &super::FaceLandmarks,
            &super::FaceAnatomyParams,
            super::Mat4,
        )>,
    ) -> Vec<u32> {
        let passes = self.passes(body, lm, detail);
        let (Some(plan), Some(final_plan)) = (passes.first(), passes.last()) else {
            return body.indices.clone();
        };
        plan.apply(verts);
        let level = match detail {
            MeshDetailLevel::Draft | MeshDetailLevel::Standard => 0,
            MeshDetailLevel::High => 1,
            MeshDetailLevel::Ultra => 2,
        };
        if detail == MeshDetailLevel::Ultra {
            final_plan.apply(verts);
        }
        if let Some((landmarks, shape, head)) = ears {
            let mut mask = body.ear_mask.clone();
            plan.refine_mask(&mut mask);
            if detail == MeshDetailLevel::Ultra {
                final_plan.refine_mask(&mut mask);
            }
            let inverse = head.inverse();
            for (v, w) in verts.iter_mut().zip(mask) {
                if w > 0.0 {
                    let bind = inverse.transform_point3(v.pos);
                    let delta = crate::face_sculpt::sculpt_ear(bind, w, landmarks, shape);
                    v.pos += head.transform_vector3(delta);
                }
            }
        }
        let forms = self.relief[level].get_or_init(|| {
            let mut rest = at_rest(body);
            plan.apply(&mut rest);
            if detail == MeshDetailLevel::Ultra {
                final_plan.apply(&mut rest);
            }
            // A coarse stretch of the mesh cannot carry forms this narrow.
            let fine: Vec<bool> = {
                let mut fine = vec![level > 0; rest.len()];
                for q in &plan.faces {
                    for &i in q {
                        fine[i as usize] = true;
                    }
                }
                fine[body.vertices.len()..].fill(true);
                fine
            };
            let form = |(v, fine): (&Vertex, bool)| match fine {
                true => relief.canon.relief(v.pos, v.normal.normalize_or_zero()),
                false => [0.0; 2],
            };
            let mut first = HashMap::new();
            let mut twins = Vec::new();
            for (i, &group) in (0u32..).zip(&final_plan.weld) {
                let old = *first.entry(group).or_insert(i);
                if old != i {
                    twins.push([i, old]);
                }
            }
            Forms {
                rise: rest.iter().zip(fine).map(form).collect(),
                twins,
            }
        });
        let mut calm = relief.calm.to_vec();
        if !calm.is_empty() {
            plan.refine_mask(&mut calm);
            if detail == MeshDetailLevel::Ultra {
                final_plan.refine_mask(&mut calm);
            }
        }
        for (i, (v, form)) in verts.iter_mut().zip(&forms.rise).enumerate() {
            let rise = form[0] * relief.strength[0] + form[1] * relief.strength[1];
            let rise = calm.get(i).map_or(rise, |left| rise * left);
            if rise != 0.0 {
                v.pos += v.normal.normalize_or_zero() * rise;
            }
        }
        for &[copy, first] in &forms.twins {
            verts[copy as usize].pos = verts[first as usize].pos;
        }
        recompute_welded_smooth_normals(
            verts,
            &final_plan.indices,
            &final_plan.weld,
            final_plan.count,
        );
        final_plan.indices.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::super::Vec2;
    use super::*;

    #[test]
    fn split_uv_edge_has_two_charts_but_one_curved_surface() {
        let quads = [[0, 1, 2, 3], [4, 5, 6, 7]];
        let groups = [0, 1, 2, 3, 1, 4, 5, 2];
        let plan = Plan::build(&quads, &groups, 6, |i| i == 0);
        let mut verts: Vec<_> = [
            (-1., 0.),
            (0., 0.),
            (0., 1.),
            (-1., 1.),
            (0., 0.),
            (1., 0.),
            (1., 1.),
            (0., 1.),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (x, y))| Vertex {
            pos: Vec3::new(x, y, x * x),
            normal: Vec3::Z,
            uv: Vec2::new(if i < 4 { 1. } else { 0. }, y),
            color: [1.; 4],
            tension: y,
            face_mask: 0.,
            material_id: 7,
            layer_id: 3.,
            part_id: 0,
        })
        .collect();
        plan.apply(&mut verts);
        recompute_welded_smooth_normals(&mut verts, &plan.indices, &plan.weld, plan.count);
        let seam: Vec<_> = verts
            .iter()
            .filter(|v| v.pos.x.abs() < 1e-6 && (v.pos.y - 0.5).abs() < 1e-6)
            .collect();
        assert_eq!(seam.len(), 2);
        assert!(seam[0].pos.z > 0.1);
        assert_eq!(seam[0].pos, seam[1].pos);
        assert_eq!(seam[0].normal, seam[1].normal);
        assert!(seam[0].normal.dot(Vec3::Z) > 0.99);
        assert!((seam[0].uv.x - seam[1].uv.x).abs() > 0.99);
        assert!((seam[0].tension - 0.5).abs() < 1e-6);
        assert_eq!(plan.indices.len(), (8 + 5) * 3);
    }
}
