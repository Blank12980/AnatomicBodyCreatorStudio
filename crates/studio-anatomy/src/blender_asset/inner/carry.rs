//! What lies under the skin of the head goes along when a portrait or a drawn
//! face gives it another form.
use super::{share_out, stylize::HeadMap, EvaluatedSculptedSubmesh, Mat4, Vec3, HANDS};
use std::collections::HashMap;

/// Patches of the skin that a vertex goes along with.
const TIES: usize = 10;

/// Size of a patch, millimetres.
const PATCH: f32 = 12.0;

/// Patches by their number, with the share of each.
type Ties = [(u16, f32); TIES];

/// A mesh under the skin of the head or the neck, in millimetres.
pub(in crate::blender_asset) struct Under {
    pub name: String,
    /// A vertebra keeps its form and moves with this joint.
    pub whole: Option<usize>,
    pub points: Vec<Vec3>,
}

#[derive(Clone, Debug)]
enum Hold {
    /// Every vertex goes with the skin over it.
    Loose(Vec<Ties>),
    /// The mesh moves as one, with the ring of skin around it.
    Whole(usize, Vec<(u16, f32)>),
}

/// What gives the head another form after the pose.
#[derive(Clone, Copy)]
pub(in crate::blender_asset) struct Form<'a> {
    pub head: Mat4,
    /// The skin starts from the head of the file and not from the one that
    /// the layers fill.
    pub is_plain: bool,
    /// The map of a portrait.
    pub map: Option<&'a HeadMap>,
}

/// Vertices of the skin that stand together, with the mean of their places at
/// rest and of their ways from the head of the file. Metres.
#[derive(Clone, Debug)]
struct Patch {
    own: Vec<u32>,
    at: Vec3,
    plain: Vec3,
}

#[derive(Clone, Debug, Default)]
pub(in crate::blender_asset) struct Carry {
    patches: Vec<Patch>,
    /// Meshes of the head by name.
    meshes: Vec<(String, Hold)>,
    /// Way from the skin of the file to the head that the layers fill, metres.
    pub plain: Vec<Vec3>,
}

/// The nearest patches weigh most. None begins or ceases to count abruptly.
fn tie(p: Vec3, patches: &[Vec3]) -> Ties {
    let mut near: Vec<(f32, u16)> = patches
        .iter()
        .zip(0u16..)
        .map(|(q, i)| (q.distance_squared(p), i))
        .collect();
    let mut ties = [(0, 0.0); TIES];
    if near.len() > TIES {
        near.select_nth_unstable_by(TIES, |a, b| a.0.total_cmp(&b.0));
    }
    let first = near.iter().map(|(far, _)| *far).fold(f32::MAX, f32::min);
    let soft = 14.0 * (9.0 + first.sqrt());
    let share = |far: f32| ((first - far) / soft).exp();
    let least = near.get(TIES).map_or(0.0, |(far, _)| share(*far));
    for (tie, &(far, i)) in ties.iter_mut().zip(&near) {
        *tie = (i, share(far) - least);
    }
    let total: f32 = ties.iter().map(|(_, share)| share).sum();
    if total > 0.0 {
        ties.iter_mut().for_each(|(_, share)| *share /= total);
    }
    ties
}

/// The patches around a mesh at its height.
fn ring(points: &[Vec3], patches: &[Vec3]) -> Vec<(u16, f32)> {
    let middle = points.iter().sum::<Vec3>() / points.len().max(1) as f32;
    let shares = patches.iter().zip(0u16..).map(|(p, i)| {
        let d = (*p - middle) / Vec3::new(60.0, 13.0, 60.0);
        (i, (-d.length_squared()).exp())
    });
    shares.filter(|(_, share)| *share > 0.01).collect()
}

impl Form<'_> {
    /// Way of a place under the skin, which was at that height at rest. Its
    /// skin came `plain` from the head of the file.
    pub fn way(&self, at: Vec3, height: f32, plain: Vec3) -> Vec3 {
        let from = if self.is_plain {
            self.head.transform_vector3(plain)
        } else {
            Vec3::ZERO
        };
        self.map
            .map_or(Vec3::ZERO, |map| map.under(at - from, height))
    }
}

impl Carry {
    /// `skin` tells the vertices around the head and where they are in
    /// millimetres, `meshes` what lies under it.
    pub fn new(
        skin: impl Iterator<Item = (u32, Vec3)>,
        meshes: &[Under],
        plain: Vec<Vec3>,
    ) -> Self {
        let mut cells: HashMap<[i32; 3], usize> = HashMap::new();
        let mut patches: Vec<(Vec3, Vec<u32>)> = Vec::new();
        for (i, p) in skin {
            let cell = (p / PATCH).floor().as_ivec3().to_array();
            let at = *cells.entry(cell).or_insert(patches.len());
            if at == patches.len() {
                patches.push((Vec3::ZERO, Vec::new()));
            }
            patches[at].0 += p;
            patches[at].1.push(i);
        }
        let middles: Vec<_> = patches
            .iter()
            .map(|(sum, own)| *sum / own.len() as f32)
            .collect();
        let tied = share_out(meshes, HANDS, |under| {
            let hold = match under.whole {
                Some(joint) => Hold::Whole(joint, ring(&under.points, &middles)),
                None => Hold::Loose(under.points.iter().map(|p| tie(*p, &middles)).collect()),
            };
            (under.name.clone(), hold)
        });
        Self {
            patches: patches
                .into_iter()
                .zip(&middles)
                .map(|((_, own), at)| Patch {
                    at: *at * 0.001,
                    plain: own
                        .iter()
                        .filter_map(|&i| plain.get(i as usize))
                        .sum::<Vec3>()
                        / own.len() as f32,
                    own,
                })
                .collect(),
            meshes: tied,
            plain,
        }
    }

    /// Takes the meshes under the head along. `drawn` tells how far the
    /// drawing of a face moves every vertex of the skin.
    pub fn along(
        &self,
        form: &Form,
        drawn: &[Vec3],
        mats: &[Mat4],
        pieces: &mut [EvaluatedSculptedSubmesh],
    ) {
        if form.map.is_none() && drawn.is_empty() {
            return;
        }
        let ways = self.patches.iter().map(|patch| {
            let at = form.head.transform_point3(patch.at);
            let drawn = patch.own.iter().filter_map(|&i| drawn.get(i as usize));
            form.way(at, patch.at.y, patch.plain) + drawn.sum::<Vec3>() / patch.own.len() as f32
        });
        let ways: Vec<_> = ways.collect();
        for (name, hold) in &self.meshes {
            let Some(piece) = pieces.iter_mut().find(|piece| piece.name == *name) else {
                continue;
            };
            match hold {
                Hold::Loose(ties) => {
                    for (v, ties) in piece.vertices.iter_mut().zip(ties) {
                        let way = ties.iter().map(|&(i, share)| ways[usize::from(i)] * share);
                        v.pos += way.sum::<Vec3>();
                    }
                    piece.even();
                }
                Hold::Whole(joint, ring) => {
                    let neck = mats[*joint];
                    let up = neck.transform_vector3(Vec3::Y).normalize_or(Vec3::Y);
                    let from = |i: usize| neck.transform_point3(self.patches[i].at);
                    let shrunk = shrink(ring, from, &ways, up);
                    piece
                        .vertices
                        .iter_mut()
                        .for_each(|v| v.pos = shrunk(v.pos));
                }
            }
        }
    }
}

/// Moves a place inside a ring of patches along with them, straight across
/// the neck. A neck that gets thinner has smaller bones.
fn shrink(
    ring: &[(u16, f32)],
    from: impl Fn(usize) -> Vec3,
    ways: &[Vec3],
    up: Vec3,
) -> impl Fn(Vec3) -> Vec3 {
    let (mut middle, mut way, mut total) = (Vec3::ZERO, Vec3::ZERO, 1e-6);
    for &(i, share) in ring {
        middle += from(usize::from(i)) * share;
        way += ways[usize::from(i)] * share;
        total += share;
    }
    let (middle, way) = (middle / total, (way / total).reject_from(up));
    let (mut along, mut far) = (0.0, 1e-9);
    for &(i, share) in ring {
        let arm = (from(usize::from(i)) - middle).reject_from(up);
        along += share * arm.dot(ways[usize::from(i)] - way);
        far += share * arm.length_squared();
    }
    let size = (along / far).clamp(-0.4, 0.2);
    move |p| p + way + (p - middle).reject_from(up) * size
}

impl EvaluatedSculptedSubmesh {
    /// Normals of a mesh without seams for the places its vertices have now.
    fn even(&mut self) {
        let mut out = vec![Vec3::ZERO; self.vertices.len()];
        for t in self.indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| self.vertices[i as usize].pos);
            let area = (b - a).cross(c - a);
            t.iter().for_each(|&i| out[i as usize] += area);
        }
        for (v, out) in self.vertices.iter_mut().zip(out) {
            v.normal = out.normalize_or(v.normal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ties_are_shares_that_change_without_a_jump() {
        let patches: Vec<_> = (0..40)
            .map(|i| Vec3::new((i % 8) as f32 * 11.0, (i / 8) as f32 * 12.0, (i % 3) as f32))
            .collect();
        let field = |p: Vec3| -> f32 {
            let ties = tie(p, &patches);
            assert!((ties.iter().map(|(_, s)| s).sum::<f32>() - 1.0).abs() < 1e-4);
            assert!(ties.iter().all(|(_, s)| *s >= 0.0));
            ties.iter()
                .map(|&(i, s)| patches[usize::from(i)].x * s)
                .sum()
        };
        let mut last = field(Vec3::new(0.0, 20.0, 9.0));
        for step in 1..=770 {
            let next = field(Vec3::new(step as f32 * 0.1, 20.0, 9.0));
            assert!((next - last).abs() < 0.6, "{step}: {last} {next}");
            last = next;
        }
    }

    #[test]
    fn a_bone_of_the_neck_keeps_its_form_and_shrinks_with_the_skin() {
        // Rings of 50 mm that get a fifth thinner and move aside.
        let from: Vec<_> = (0..60)
            .map(|i| {
                let turn = (i % 12) as f32 * std::f32::consts::TAU / 12.0;
                Vec3::new(50.0 * turn.cos(), (i / 12) as f32 * 10.0, 50.0 * turn.sin())
            })
            .collect();
        let ways: Vec<_> = from
            .iter()
            .map(|p| Vec3::new(4.0 - 0.2 * p.x, 7.0, -0.2 * p.z))
            .collect();
        let ring = ring(&[Vec3::new(0.0, 20.0, -10.0)], &from);
        let moved = shrink(&ring, |i| from[i], &ways, Vec3::Y);
        for p in [Vec3::new(10.0, 24.0, -20.0), Vec3::new(-8.0, 15.0, 6.0)] {
            // It stays at its height, whatever the skin does.
            let to = Vec3::new(4.0 + 0.8 * p.x, p.y, 0.8 * p.z);
            assert!(moved(p).distance(to) < 1.2, "{p} to {}", moved(p));
        }
    }

    #[test]
    fn a_head_that_moves_as_a_whole_takes_everything_along() {
        let from: Vec<_> = (0..200)
            .map(|i| Vec3::new((i % 20) as f32 * 7.0, (i / 20) as f32 * 9.0, 0.0))
            .collect();
        let skull = Under {
            name: "Skull".to_owned(),
            whole: None,
            points: vec![Vec3::new(40.0, 30.0, -20.0), Vec3::new(90.0, 50.0, -9.0)],
        };
        let carry = Carry::new((0..).zip(from.iter().copied()), &[skull], Vec::new());
        let way = Vec3::new(0.01, -0.02, 0.03);
        let Hold::Loose(ties) = &carry.meshes[0].1 else {
            panic!("the skull bends with the skin");
        };
        assert_eq!(ties.len(), 2);
        for ties in ties {
            let sum: Vec3 = ties.iter().map(|&(_, share)| way * share).sum();
            assert!(sum.distance(way) < 1e-6);
        }
    }
}
