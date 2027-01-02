//! Edges of close-fitting cloth. A pattern line is even in the bind pose, but
//! where the sliders stretch the skin it bends at every edge of the coarse
//! mesh. Here it is evened out along its own way, and the cloth beside it
//! gives way. Corners of the pattern stay, as their form is known at rest.
use super::super::{smoothstep01, EvaluatedVertex, SculptedSubmesh, Vec3};
use super::Binding;
use std::collections::HashMap;
use studio_math::IVec3;

/// Way along the edge over which it is evened out, metres at rest.
const EVEN: f32 = 0.015;
/// Width of the cloth that goes along with its edge.
const GIVE: f32 = 0.020;
/// No point of the edge moves farther than this.
const MOST: f32 = 0.008;

/// A point of the edge.
#[derive(Clone, Copy, Debug)]
struct Point {
    vertex: u32,
    /// Where its neighbours begin in the list of shares, and how many it has.
    from: u32,
    count: u32,
    /// Points some way before and after it. They tell where the edge runs.
    ends: [u32; 2],
    /// From the evened edge back to the pattern line, along and across it.
    back: [f32; 2],
}

/// Cloth beside the edge, with the points it goes along with.
#[derive(Clone, Copy, Debug)]
struct Beside {
    vertex: u32,
    shares: [(u32, f32); 6],
}

#[derive(Clone, Debug, Default)]
pub(super) struct Hems {
    points: Vec<Point>,
    /// Vertices along the edge and their shares.
    along: Vec<(u32, f32)>,
    beside: Vec<Beside>,
}

/// Vertices along every open edge, in order.
pub(super) fn loops(indices: &[u32]) -> Vec<Vec<u32>> {
    let sides = |t: &[u32]| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]];
    let all: HashMap<[u32; 2], ()> = indices
        .chunks_exact(3)
        .flat_map(sides)
        .map(|side| (side, ()))
        .collect();
    let mut open: Vec<[u32; 2]> = all.into_keys().collect();
    let closed: std::collections::HashSet<[u32; 2]> = open.iter().copied().collect();
    open.retain(|&[a, b]| !closed.contains(&[b, a]));
    open.sort_unstable();
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for [a, b] in &open {
        next.entry(*a).or_default().push(*b);
    }
    let mut loops = Vec::new();
    for [first, _] in open {
        let mut line = Vec::new();
        let mut at = first;
        while let Some(b) = next.get_mut(&at).and_then(Vec::pop) {
            line.push(at);
            at = b;
        }
        if line.len() > 2 && at == first {
            loops.push(line);
        }
    }
    loops
}

/// The way along the edge and across it, both on the surface.
fn frame(way: Vec3, normal: Vec3) -> [Vec3; 2] {
    let along = way.reject_from_normalized(normal).normalize_or_zero();
    [along, normal.cross(along)]
}

impl Hems {
    pub fn find(bindings: &[Binding], indices: &[u32], body: &SculptedSubmesh) -> Self {
        let rest: Vec<(Vec3, Vec3)> = bindings
            .iter()
            .map(|b| {
                let normals = b.tri.map(|i| body.vertices[i as usize].normal);
                let parts = normals.into_iter().zip(b.weights.to_array());
                let normal: Vec3 = parts.map(|(n, w)| n * w).sum();
                (b.rest(body), normal.normalize_or_zero())
            })
            .collect();
        let mut hems = Self::default();
        let mut widths = Vec::new();
        for line in loops(indices) {
            hems.follow(&line, &rest, &mut widths);
        }
        let evened = hems.evened(|v| rest[v as usize].0);
        for i in 0..hems.points.len() {
            let Point { vertex, ends, .. } = hems.points[i];
            let (at, normal) = rest[vertex as usize];
            let way = evened[ends[1] as usize] - evened[ends[0] as usize];
            let off = at - evened[i];
            hems.points[i].back = frame(way, normal).map(|side| side.dot(off));
        }
        hems.spread(&rest, &widths);
        hems
    }

    /// Takes one closed edge and the share of every neighbour in reach.
    fn follow(&mut self, line: &[u32], rest: &[(Vec3, Vec3)], widths: &mut Vec<f32>) {
        let (count, first) = (line.len(), self.points.len() as u32);
        let gap = |i: usize| {
            let [a, b] = [i, i + 1].map(|k| rest[line[k % count] as usize].0);
            a.distance(b)
        };
        let gaps: Vec<f32> = (0..count).map(gap).collect();
        for i in 0..count {
            let width = |k: usize| 0.5 * (gaps[k] + gaps[(k + count - 1) % count]);
            widths.push(width(i));
            let from = self.along.len();
            self.along.push((line[i], width(i)));
            let mut ends = [i, i];
            for (end, ahead) in [(0, false), (1, true)] {
                let (mut k, mut way) = (i, 0.0);
                for _ in 0..count / 2 {
                    let last = k;
                    k = if ahead { k + 1 } else { k + count - 1 } % count;
                    way += gaps[if ahead { last } else { k }];
                    if way < 0.5 * EVEN || ends[end] == i {
                        ends[end] = k;
                    }
                    if way > 2.5 * EVEN {
                        break;
                    }
                    let share = width(k) * (-0.5 * (way / EVEN).powi(2)).exp();
                    self.along.push((line[k], share));
                }
            }
            let all: f32 = self.along[from..].iter().map(|(_, w)| w).sum();
            for (_, w) in &mut self.along[from..] {
                *w /= all.max(1e-9);
            }
            self.points.push(Point {
                vertex: line[i],
                from: from as u32,
                count: (self.along.len() - from) as u32,
                ends: ends.map(|k| first + k as u32),
                back: [0.0; 2],
            });
        }
    }

    /// Finds the cloth beside the edges.
    fn spread(&mut self, rest: &[(Vec3, Vec3)], widths: &[f32]) {
        let cell = |p: Vec3| (p / GIVE).floor().as_ivec3();
        let mut cells: HashMap<IVec3, Vec<u32>> = HashMap::new();
        let mut is_edge = vec![false; rest.len()];
        for (i, p) in (0u32..).zip(&self.points) {
            is_edge[p.vertex as usize] = true;
            cells
                .entry(cell(rest[p.vertex as usize].0))
                .or_default()
                .push(i);
        }
        let around = || {
            (-1..=1).flat_map(|x| {
                (-1..=1).flat_map(move |y| (-1..=1).map(move |z| IVec3::new(x, y, z)))
            })
        };
        let mut near: Vec<(f32, u32)> = Vec::new();
        for (vertex, (at, normal)) in (0u32..).zip(rest) {
            if is_edge[vertex as usize] {
                continue;
            }
            near.clear();
            let home = cell(*at);
            for &i in around()
                .filter_map(|step| cells.get(&(home + step)))
                .flatten()
            {
                let (place, out) = rest[self.points[i as usize].vertex as usize];
                let far = place.distance(*at);
                if far < GIVE && out.dot(*normal) > 0.2 {
                    near.push((far, i));
                }
            }
            near.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let Some(&(closest, _)) = near.first() else {
                continue;
            };
            let mut shares = [(0, 0.0); 6];
            let share = |far: f32, i: u32| widths[i as usize] / (far * far + 1e-7);
            for (slot, &(far, i)) in shares.iter_mut().zip(&near) {
                *slot = (i, share(far, i));
            }
            let all: f32 = shares.iter().map(|(_, w)| w).sum();
            let fade = 1.0 - smoothstep01(closest / GIVE);
            for (_, w) in &mut shares {
                *w *= fade / all.max(1e-9);
            }
            self.beside.push(Beside { vertex, shares });
        }
    }

    /// Every point of the edge in the middle of its neighbours.
    fn evened(&self, at: impl Fn(u32) -> Vec3) -> Vec<Vec3> {
        let even = |p: &Point| {
            let own = &self.along[p.from as usize..][..p.count as usize];
            own.iter().map(|&(v, w)| at(v) * w).sum()
        };
        self.points.iter().map(even).collect()
    }

    /// Evens out the edges of the posed cloth. Nothing leaves the surface.
    pub fn even(&self, cloth: &mut [EvaluatedVertex]) {
        let evened = self.evened(|v| cloth[v as usize].pos);
        let shift = |(p, even): (&Point, &Vec3)| {
            let v = &cloth[p.vertex as usize];
            let way = evened[p.ends[1] as usize] - evened[p.ends[0] as usize];
            let [along, across] = frame(way, v.normal);
            let to = *even + along * p.back[0] + across * p.back[1];
            (to - v.pos)
                .reject_from_normalized(v.normal)
                .clamp_length_max(MOST)
        };
        let shifts: Vec<Vec3> = self.points.iter().zip(&evened).map(shift).collect();
        for (p, shift) in self.points.iter().zip(&shifts) {
            cloth[p.vertex as usize].pos += *shift;
        }
        for b in &self.beside {
            let v = &mut cloth[b.vertex as usize];
            let shift: Vec3 = b.shares.iter().map(|&(i, w)| shifts[i as usize] * w).sum();
            v.pos += shift.reject_from_normalized(v.normal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{
        couture::tests::asset, deform_sculpted_character, CausalDeformParams, MeshDetailLevel,
        SubmeshLayer,
    };
    use super::super::{Panel, BASE};
    use super::*;

    /// Turn of a line within the cloth at every point, in degrees, seen over
    /// six millimetres of the pattern to both sides.
    fn turns(line: &[u32], rest: &[Vec3], cloth: &[(Vec3, Vec3)]) -> Vec<f32> {
        let count = line.len();
        let apart = |k: usize, i: usize| {
            let [a, b] = [k, i].map(|k| rest[line[k] as usize]);
            a.distance(b)
        };
        let reach = |i: usize, step: usize| {
            let steps = (1..count).map(|n| (i + n * step) % count);
            steps.into_iter().find(|&k| apart(k, i) >= 6.0).unwrap()
        };
        (0..count)
            .map(|i| {
                let [a, b, c] =
                    [reach(i, count - 1), i, reach(i, 1)].map(|k| cloth[line[k] as usize]);
                let (before, after) = (b.0 - a.0, c.0 - b.0);
                let side = b.1.dot(before.cross(after));
                let ahead = before
                    .reject_from_normalized(b.1)
                    .dot(after.reject_from_normalized(b.1));
                side.atan2(ahead).to_degrees()
            })
            .collect()
    }

    #[test]
    fn edges_stay_even_on_any_bust_and_any_seat() {
        let asset = asset("female");
        let mut skins = asset.submeshes.iter();
        let skin = skins
            .find(|sm| sm.layer == SubmeshLayer::L3Body && sm.material_id == 7)
            .unwrap();
        let forms = [
            (-0.6, -0.4, 4.0),
            (0.0, 0.0, 3.5),
            (0.5, 0.5, 7.5),
            (1.0, 1.0, 14.0),
        ];
        for (bust, seat, most) in forms {
            for outfit_style in [CausalDeformParams::BLACK_UNDERWEAR, 1] {
                let p = CausalDeformParams {
                    hair_style: 0,
                    outfit_style,
                    bust_size: bust,
                    glute_volume: seat,
                    ..Default::default()
                };
                let panels: &[Panel] = match outfit_style {
                    1 => asset.sportswear.as_slice(),
                    _ => asset.underwear.as_ref().unwrap(),
                };
                let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
                let pieces = ch.submeshes.iter().filter(|sm| sm.name == BASE);
                for (piece, panel) in pieces.zip(panels) {
                    let rest = panel.rest(skin);
                    let normal = |b: &Binding| {
                        let normals = b.tri.map(|i| skin.vertices[i as usize].normal);
                        let parts = normals.into_iter().zip(b.weights.to_array());
                        parts.map(|(n, w)| n * w).sum::<Vec3>().normalize()
                    };
                    let flat: Vec<_> = rest
                        .iter()
                        .copied()
                        .zip(panel.bindings.iter().map(normal))
                        .collect();
                    let posed = piece.vertices.iter().map(|v| (v.pos * 1000.0, v.normal));
                    let posed: Vec<_> = posed.collect();
                    for line in loops(&panel.indices) {
                        let cut = turns(&line, &rest, &flat);
                        let worn = turns(&line, &rest, &posed);
                        let bends = cut.iter().zip(&worn).map(|(a, b)| (b - a).abs());
                        let bend = bends.fold(0.0, f32::max);
                        assert!(
                            bend < most,
                            "{bend} degrees on outfit {outfit_style} with bust {bust}, seat {seat}"
                        );
                    }
                }
            }
        }
    }
}
