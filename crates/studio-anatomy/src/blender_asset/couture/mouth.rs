//! The inside of a drawn mouth. The skin is cut along the line on which the
//! lips meet, and a closed pocket hangs on that very edge, so there is nothing
//! to look through from any side. Teeth and tongue lie in the pocket as plain
//! shapes. The line between the lips hangs on the upper one.
use std::collections::{HashMap, HashSet};

use super::super::{
    edge_key, smoothstep01, EvaluatedSculptedSubmesh, EvaluatedVertex, Mat4, SculptedSubmesh,
    SubmeshLayer,
};
use super::canvas::{hex, mix, Ink};
use super::eyes::linear;
use super::{Teeth, Vec2, Vec3};

/// The line on which the lips meet.
#[derive(Clone, Debug, Default)]
pub(in crate::blender_asset) struct Rim {
    /// Control vertices around the mouth, from the left corner over the upper
    /// lip to the right one and back over the lower lip.
    pub(in crate::blender_asset) ring: Vec<u32>,
    /// Faces of the control mesh behind the ring.
    pub(in crate::blender_asset) hidden: HashSet<u32>,
    /// 1 on the upper lip, -1 on the lower one.
    side: Vec<f32>,
}

/// The part of the control mesh around the mouth, joined across its seams.
struct Patch<'a> {
    body: &'a SculptedSubmesh,
    /// Number and corners of each face.
    faces: Vec<(u32, [u32; 4])>,
    /// Faces around a point and on both sides of an edge.
    around: HashMap<u32, Vec<usize>>,
    beside: HashMap<u64, Vec<usize>>,
    /// Edges at which the skin goes on outside of this part.
    border: HashSet<u64>,
}

impl<'a> Patch<'a> {
    fn new(body: &'a SculptedSubmesh, near: impl Fn(u32) -> bool) -> Self {
        let mut patch = Self {
            body,
            faces: Vec::new(),
            around: HashMap::new(),
            beside: HashMap::new(),
            border: HashSet::new(),
        };
        for (i, q) in (0u32..).zip(&body.quads) {
            let inside = q.map(&near);
            let q = q.map(|v| body.seam_weld_groups[v as usize]);
            if inside.contains(&false) {
                let kept = (0..4).filter(|&k| inside[k] && inside[(k + 1) % 4]);
                let edges = kept.map(|k| edge_key(q[k], q[(k + 1) % 4]));
                patch.border.extend(edges);
                continue;
            }
            let face = patch.faces.len();
            for k in 0..4 {
                patch.around.entry(q[k]).or_default().push(face);
                let edge = edge_key(q[k], q[(k + 1) % 4]);
                patch.beside.entry(edge).or_default().push(face);
            }
            patch.faces.push((i, q));
        }
        patch
    }

    /// Points joined to this one by an edge.
    fn next_to(&self, point: u32) -> HashSet<u32> {
        let faces = self.around.get(&point).into_iter().flatten();
        faces
            .flat_map(|&f| {
                let q = self.faces[f].1;
                let k = q.iter().position(|&p| p == point).unwrap_or_default();
                [q[(k + 1) % 4], q[(k + 3) % 4]]
            })
            .collect()
    }

    /// Follows a row of faces straight on until it closes.
    fn row(&self, from: u32, to: u32) -> Option<Vec<u32>> {
        let mut row = vec![from, to];
        while row.len() < 200 {
            let [.., a, b] = row[..] else { return None };
            let beside = self.beside.get(&edge_key(a, b)).into_iter().flatten();
            let turn: HashSet<u32> = beside.flat_map(|&f| self.faces[f].1).collect();
            let mut ahead = self.next_to(b).into_iter().filter(|p| !turn.contains(p));
            let next = ahead.next().filter(|_| ahead.next().is_none())?;
            if next == from {
                return Some(row);
            }
            row.push(next);
        }
        None
    }

    /// All faces that can be reached without crossing the ring.
    fn flood(&self, start: usize, ring: &HashSet<u64>) -> HashSet<usize> {
        let mut seen = HashSet::from([start]);
        let mut open = vec![start];
        while let Some(face) = open.pop() {
            let q = self.faces[face].1;
            for k in 0..4 {
                let edge = edge_key(q[k], q[(k + 1) % 4]);
                if ring.contains(&edge) {
                    continue;
                }
                for &other in self.beside.get(&edge).into_iter().flatten() {
                    if seen.insert(other) {
                        open.push(other);
                    }
                }
            }
        }
        seen
    }

    /// Whether a piece belongs to the skin around this part.
    fn goes_on(&self, piece: &HashSet<usize>) -> bool {
        piece.iter().any(|&f| {
            let q = self.faces[f].1;
            (0..4).any(|k| self.border.contains(&edge_key(q[k], q[(k + 1) % 4])))
        })
    }

    /// Vertex of the skin at a point, on one of these faces.
    fn vertex(&self, point: u32, faces: impl Iterator<Item = usize>) -> Option<u32> {
        let groups = &self.body.seam_weld_groups;
        let mut all = faces.flat_map(|f| self.body.quads[self.faces[f].0 as usize]);
        all.find(|&v| groups[v as usize] == point)
    }
}

impl Rim {
    /// `points` are millimetres from the point between the eyes, `lips` is
    /// the middle of the closed mouth among them.
    pub(super) fn find(points: &[Vec3], body: &SculptedSubmesh, lips: Vec2) -> Self {
        Self::follow(points, body, lips).unwrap_or_default()
    }

    fn follow(points: &[Vec3], body: &SculptedSubmesh, lips: Vec2) -> Option<Self> {
        let patch = Patch::new(body, |v| {
            let p = points[v as usize];
            p.x.abs() < 48.0 && p.y > -105.0 && p.y < -20.0 && p.z > -20.0
        });
        // The lower lip carries the upper one on the row that looks straight
        // up. The same row returns over the upper lip.
        let level = |v: u32| body.vertices[v as usize].normal.y;
        let middle = (0..points.len() as u32)
            .filter(|&v| {
                let p = points[v as usize] - lips.extend(0.0);
                p.x.abs() < 0.2 && p.y.abs() < 6.0 && p.z > 70.0
            })
            .max_by(|&a, &b| level(a).total_cmp(&level(b)))?;
        let groups = &body.seam_weld_groups;
        let mut first = HashMap::new();
        for (v, &g) in (0u32..).zip(groups) {
            first.entry(g).or_insert(v);
        }
        let at = |g: u32| points[first[&g] as usize];
        let start = groups[middle as usize];
        let left = patch
            .next_to(start)
            .into_iter()
            .max_by(|&a, &b| at(a).x.total_cmp(&at(b).x))?;
        let mut row = patch.row(start, left)?;
        let corner = (0..row.len()).max_by(|&a, &b| at(row[a]).x.total_cmp(&at(row[b]).x))?;
        row.rotate_left(corner);

        // The smaller of the two parts it leaves is the inside.
        let edges: HashSet<_> = (0..row.len())
            .map(|k| edge_key(row[k], row[(k + 1) % row.len()]))
            .collect();
        let sides = patch.beside.get(&edge_key(row[0], row[1]))?;
        let parts: Vec<_> = sides.iter().map(|&f| patch.flood(f, &edges)).collect();
        let [a, b] = &parts[..] else { return None };
        let (inner, outer) = if a.len() < b.len() { (a, b) } else { (b, a) };
        let mut hidden = inner.clone();
        // The modelled lining is a piece of its own, not joined to the lips.
        // Other pieces are corners of the skin around.
        let mut seen: HashSet<_> = inner.union(outer).copied().collect();
        for f in 0..patch.faces.len() {
            if !seen.contains(&f) {
                let piece = patch.flood(f, &edges);
                seen.extend(&piece);
                if !patch.goes_on(&piece) {
                    hidden.extend(piece);
                }
            }
        }
        let hidden = hidden.into_iter().map(|f| patch.faces[f].0).collect();
        let ring = row
            .iter()
            .map(|&g| {
                let faces = patch.around[&g].iter().copied();
                patch.vertex(g, faces.filter(|f| outer.contains(f)))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            side: ring.iter().map(|&v| -level(v)).collect(),
            ring,
            hidden,
        })
    }

    pub(in crate::blender_asset) fn is_found(&self) -> bool {
        !self.ring.is_empty()
    }

    /// Hangs the drawn mouth on the edge of the finished skin. `ring` is the
    /// rim with the points that refinement added to it.
    pub(in crate::blender_asset) fn draw(
        &self,
        verts: &[EvaluatedVertex],
        ring: &[u32],
        head: Mat4,
        teeth: Teeth,
    ) -> EvaluatedSculptedSubmesh {
        let inverse = head.inverse();
        let share = ring.len() / self.ring.len();
        let edge: Vec<_> = ring
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let (k, part) = (i / share, (i % share) as f32 / share as f32);
                let next = self.side[(k + 1) % self.side.len()];
                let world = verts[v as usize].pos;
                Edge {
                    world,
                    at: inverse.transform_point3(world) * 1000.0,
                    side: self.side[k] + (next - self.side[k]) * part,
                }
            })
            .collect();
        let line = |side: f32| -> Vec<Vec3> {
            let on = edge.iter().filter(|e| e.side * side > 0.3);
            on.map(|e| e.at).collect()
        };
        let (upper, lower) = (line(1.0), line(-1.0));
        let gap = lip(&upper, 0.0).x - lip(&lower, 0.0).x;
        let mut mouth = Mouth {
            head,
            half: edge.iter().map(|e| e.at.x.abs()).fold(1.0, f32::max),
            open: smoothstep01((gap - 1.8) / 3.2),
            edge,
            upper,
            lower,
            out: EvaluatedSculptedSubmesh {
                name: "Drawn | Mouth:23".into(),
                layer: SubmeshLayer::L3FaceDetail,
                material_id: 23,
                vertices: Vec::new(),
                indices: Vec::new(),
            },
        };
        mouth.pocket();
        mouth.tongue();
        mouth.teeth(teeth);
        mouth.line();
        mouth.out
    }
}

const DEEP: u32 = 0x2b070d;
const FLESH: u32 = 0x7a2029;
const LINE: u32 = 0x6e2a35;

/// A point of the cut and the lip it belongs to.
#[derive(Clone, Copy)]
struct Edge {
    world: Vec3,
    at: Vec3,
    side: f32,
}

struct Mouth {
    head: Mat4,
    edge: Vec<Edge>,
    upper: Vec<Vec3>,
    lower: Vec<Vec3>,
    half: f32,
    /// 0 while the lips rest on each other, 1 as soon as they are apart.
    open: f32,
    out: EvaluatedSculptedSubmesh,
}

/// Smooth height and depth of a lip over X.
fn lip(line: &[Vec3], x: f32) -> Vec2 {
    let (mut sum, mut total) = (Vec2::ZERO, 1e-6);
    for p in line {
        let w = (-((p.x - x) / 2.4).powi(2)).exp();
        sum += Vec2::new(p.y, p.z) * w;
        total += w;
    }
    sum / total
}

impl Mouth {
    fn dot(&mut self, at: Vec3, color: Ink) -> u32 {
        let normal = self.head.transform_vector3(Vec3::Z).normalize_or(Vec3::Z);
        self.out.vertices.push(EvaluatedVertex {
            pos: self.head.transform_point3(at * 0.001),
            normal,
            uv: Vec2::ZERO,
            color: linear(color),
            layer_id: 2.0,
            material_id: self.out.material_id,
            face_mask: 1.0,
            tension: 0.0,
            part_id: 2,
        });
        self.out.vertices.len() as u32 - 1
    }

    fn quad(&mut self, q: [u32; 4]) {
        self.out
            .indices
            .extend([q[0], q[1], q[2], q[0], q[2], q[3]]);
    }

    /// Starts on the cut and closes at the throat.
    fn pocket(&mut self) {
        // Depth, room behind the lip, size about the middle, darkness.
        const ROWS: [(f32, f32, f32, f32); 9] = [
            (0.0, 0.0, 1.0, 0.0),
            (1.2, 0.5, 1.0, 0.15),
            (3.0, 1.8, 1.0, 0.45),
            (6.0, 4.6, 1.0, 0.80),
            (10.0, 7.0, 1.0, 1.0),
            (14.5, 7.0, 0.86, 1.0),
            (18.5, 5.0, 0.62, 1.0),
            (21.5, 2.0, 0.32, 1.0),
            (22.5, 0.0, 0.0, 1.0),
        ];
        let ring = self.edge.clone();
        let n = ring.len() as u32;
        let middle = ring.iter().map(|e| e.at).sum::<Vec3>() / n as f32;
        let base = self.out.vertices.len() as u32;
        for (deep, room, size, dark) in ROWS {
            for &Edge { at: p, side, .. } in &ring {
                // The corners of the mouth and the hollow over the chin
                // leave less room.
                let part = if side < 0.0 { 0.35 } else { 0.8 };
                let inner = (1.0 - (p.x / self.half).powi(4)).max(0.0) * part;
                let level = p.z + (middle.z - p.z) * (deep / 16.0).min(1.0);
                let wall = p + Vec3::Y * (side * room * inner);
                let at = (middle + (wall - middle) * size).with_z(level - deep);
                self.dot(at, mix(hex(FLESH), hex(DEEP), dark));
            }
        }
        // The first row is the edge of the skin itself, without rounding.
        for (v, edge) in self.out.vertices[base as usize..].iter_mut().zip(&ring) {
            v.pos = edge.world;
        }
        for j in 0..ROWS.len() as u32 - 1 {
            for i in 0..n {
                let (a, b) = (base + j * n + i, base + j * n + (i + 1) % n);
                self.quad([a, a + n, b + n, b]);
            }
        }
    }

    /// A soft mound that rests behind the lower lip.
    fn tongue(&mut self) {
        const ACROSS: u32 = 14;
        const ALONG: u32 = 12;
        let low = lip(&self.lower, 0.0);
        let rest = low.x + 0.4 - 4.4 * (1.0 - self.open);
        let (tip, shade) = (hex(0xd4636c), hex(0x8f2f3a));
        let base = self.out.vertices.len() as u32;
        for j in 0..=ALONG {
            for i in 0..=ACROSS {
                let u = 2.0 * i as f32 / ACROSS as f32 - 1.0;
                let v = j as f32 / ALONG as f32;
                let point = ((v - 0.45) / 0.55).max(0.0);
                let wide = 0.62 * self.half * (1.0 - point * point).max(0.0).sqrt();
                let groove = 0.7 * (-(u / 0.22).powi(2)).exp();
                let at = Vec3::new(
                    u * wide,
                    rest + 3.0 * (1.0 - u * u) - groove - 3.0 * point.powi(3),
                    low.y - 20.0 + 14.0 * v,
                );
                let light = smoothstep01(v * 1.2) * (1.0 - 0.45 * groove);
                self.dot(at, mix(shade, tip, light));
            }
        }
        let n = ACROSS + 1;
        for j in 0..ALONG {
            for i in 0..ACROSS {
                let a = base + j * n + i;
                self.quad([a, a + n, a + n + 1, a + 1]);
            }
        }
    }

    /// One band without gaps, the way teeth are drawn, that runs out towards
    /// the corners. Points hang from it. Closed lips cover it.
    fn teeth(&mut self, teeth: Teeth) {
        const COLS: u32 = 48;
        let base = self.out.vertices.len() as u32;
        let (white, shade) = (hex(0xfdf6f4), hex(0xd9bfc4));
        for i in 0..=COLS {
            let u = 2.0 * i as f32 / COLS as f32 - 1.0;
            let x = 0.86 * self.half * u;
            let edge = lip(&self.upper, x);
            let z = edge.y - 3.2 - 3.0 * u * u;
            let show = 3.2 * (1.0 - u * u).max(0.0).powf(0.7);
            let point = match teeth {
                Teeth::Even => 0.0,
                Teeth::Fangs => 3.0 * (1.0 - ((x.abs() - 0.48 * self.half) / 1.7).abs()).max(0.0),
                Teeth::Sharp => {
                    let saw = (x / 3.2 + 0.5).rem_euclid(1.0);
                    2.8 * (1.0 - (2.0 * saw - 1.0).abs()) * (1.0 - u.powi(6))
                }
            };
            // The ends run out under the lip.
            let hang = (show + point) * self.open - 1.6 * (1.0 - self.open).max(u.powi(8));
            let dim = smoothstep01((u.abs() - 0.45) / 0.5);
            let color = mix(white, shade, dim);
            self.dot(Vec3::new(x, edge.x + 4.6, z - 0.8), mix(color, shade, 0.7));
            self.dot(Vec3::new(x, edge.x + 1.8, z), color);
            let tip = Vec3::new(x, edge.x - hang, z - 0.3);
            self.dot(tip, color);
            // The palate: without it the far teeth show their back.
            self.dot(tip + Vec3::Y * (point * self.open), hex(DEEP));
        }
        for i in 0..COLS {
            for j in 0..2 {
                let a = base + i * 4 + j;
                self.quad([a, a + 1, a + 5, a + 4]);
            }
        }
        let palate = |i: u32| base + i * 4 + 3;
        for i in 0..COLS / 2 {
            let far = COLS - i;
            self.quad([palate(i), palate(i + 1), palate(far - 1), palate(far)]);
        }
    }

    /// The line between the lips, strongest in the middle.
    fn line(&mut self) {
        let base = self.out.vertices.len() as u32;
        let x = |i: &usize| self.edge[*i].at.x;
        let right = (0..self.edge.len()).min_by(|a, b| x(a).total_cmp(&x(b)));
        let count = right.unwrap_or_default();
        for i in 0..=count {
            let p = self.edge[i].at;
            let u = p.x / self.half;
            let thick = 0.95 - 0.6 * u * u;
            let front = p + Vec3::Z * 1.2;
            self.dot(front + Vec3::Y * 0.25, hex(LINE));
            self.dot(front - Vec3::Y * (thick - 0.25), hex(LINE));
        }
        for i in 0..count as u32 {
            let a = base + i * 2;
            self.quad([a, a + 1, a + 3, a + 2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{
        deform_sculpted_character, CausalDeformParams, EvaluatedSculptedCharacter, MeshDetailLevel,
    };
    use super::super::tests::{asset, skin_name};
    use super::*;

    /// True when a ray meets one of the triangles, for `single` ones on the
    /// side that is drawn.
    fn stops(faces: &[[Vec3; 3]], single: bool, from: Vec3, way: Vec3) -> bool {
        // Rays along a shared edge must not slip through between its faces.
        const EDGE: f32 = 1e-3;
        faces.iter().any(|t| {
            let [a, b, c] = t.map(|p| p - from);
            let (e, f) = (b - a, c - a);
            let h = way.cross(f);
            let det = e.dot(h);
            if det.abs() < 1e-14 || (single && det < 0.0) {
                return false;
            }
            let u = -a.dot(h) / det;
            let q = (-a).cross(e);
            let v = way.dot(q) / det;
            u >= -EDGE && v >= -EDGE && u + v <= 1.0 + EDGE && f.dot(q) / det > 0.0
        })
    }

    fn piece<'a>(ch: &'a EvaluatedSculptedCharacter, name: &str) -> &'a EvaluatedSculptedSubmesh {
        ch.submeshes.iter().find(|s| s.name.contains(name)).unwrap()
    }

    fn open_mouth(name: &str, detail: MeshDetailLevel) -> EvaluatedSculptedCharacter {
        let mut p = CausalDeformParams {
            jaw_open: 1.0,
            hair_style: 0,
            ..CausalDeformParams::default()
        };
        p.design.adult = true;
        deform_sculpted_character(asset(name), &p, detail)
    }

    #[test]
    fn the_pocket_hangs_on_the_very_edge_of_the_lips() {
        for name in ["female", "male"] {
            for detail in [
                MeshDetailLevel::Draft,
                MeshDetailLevel::Standard,
                MeshDetailLevel::Ultra,
            ] {
                let ch = open_mouth(name, detail);
                let skin = piece(&ch, skin_name(asset(name)));
                let mouth = piece(&ch, "Mouth");
                let key = |v: &EvaluatedVertex| (v.pos * 1e6).round().as_ivec3();
                let open_edges = |sm: &EvaluatedSculptedSubmesh, last: usize| {
                    let mut edges = HashMap::new();
                    for t in sm.indices[..last].chunks_exact(3) {
                        let p = [0, 1, 2].map(|k| key(&sm.vertices[t[k] as usize]).to_array());
                        for k in 0..3 {
                            let (a, b) = (p[k], p[(k + 1) % 3]);
                            if a != b {
                                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
                            }
                        }
                    }
                    edges.retain(|_, n| *n == 1);
                    edges.into_keys().collect::<HashSet<_>>()
                };
                // The pocket comes first and has one opening: the lips.
                let ring = 38 * [1, 2, 0, 4][detail as usize];
                let pocket = open_edges(mouth, ring * 8 * 6);
                assert_eq!(pocket.len(), ring, "{name} {detail:?}");
                let skin = open_edges(skin, skin.indices.len());
                // The skin is whole everywhere else, on the seams of the
                // drawing too, and nothing of the modelled lining is left.
                let other: Vec<_> = skin.symmetric_difference(&pocket).collect();
                assert!(other.is_empty(), "{name} {detail:?}: {other:?}");
            }
        }
    }

    #[test]
    fn an_open_mouth_shows_no_daylight_from_any_side() {
        for name in ["female", "male"] {
            let ch = open_mouth(name, MeshDetailLevel::Standard);
            let mouth = piece(&ch, "Mouth");
            let eyes = ch.eye_world_y;
            let faces = |sm: &EvaluatedSculptedSubmesh| -> Vec<[Vec3; 3]> {
                let all = sm.indices.chunks_exact(3);
                all.map(|t| [0, 1, 2].map(|k| sm.vertices[t[k] as usize].pos))
                    .filter(|t| t[0].y > eyes - 0.16 && t[0].y < eyes + 0.02)
                    .collect()
            };
            let pocket = faces(mouth);
            let skin = faces(piece(&ch, skin_name(asset(name))));
            let ring: Vec<_> = mouth.vertices[..76].iter().map(|v| v.pos).collect();
            let middle = ring.iter().sum::<Vec3>() / ring.len() as f32;
            for yaw in [-60.0f32, -30.0, 0.0, 30.0, 60.0] {
                for pitch in [-30.0f32, 0.0, 30.0] {
                    let (sin, cos) = yaw.to_radians().sin_cos();
                    let (rise, flat) = pitch.to_radians().sin_cos();
                    let way = -Vec3::new(sin * flat, rise, cos * flat);
                    for (i, &edge) in ring.iter().enumerate().step_by(3) {
                        // The whole line of sight, from the viewer on.
                        let from = middle.lerp(edge, 0.97) - way * 0.2;
                        let seen =
                            stops(&pocket, false, from, way) || stops(&skin, true, from, way);
                        assert!(seen, "{name} {yaw} {pitch} {i}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_shape_of_the_teeth_is_a_choice() {
        let asset = asset("female");
        let mut seen = Vec::new();
        for teeth in Teeth::ALL {
            let mut p = CausalDeformParams::mira();
            p.design.teeth = teeth;
            p.jaw_open = 0.7;
            let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
            let shape: Vec<_> = piece(&ch, "Mouth").vertices.iter().map(|v| v.pos).collect();
            assert!(seen.iter().all(|old| *old != shape));
            seen.push(shape);
        }
    }
}
