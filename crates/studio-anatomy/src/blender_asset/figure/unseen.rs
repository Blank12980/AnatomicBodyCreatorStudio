//! What nobody can see below a top stays out of a file. In the studio the
//! cloth keeps clear of the skin in every pose. A file has only joints for
//! that, and the skin would come through close to the collar.
use super::super::overlap::{Faces, Ray};
use super::super::{share_out, EvaluatedSculptedSubmesh, EvaluatedVertex, SubmeshLayer, Vec3};

/// Cloth farther away than this does not hide a place by itself.
const NEAR: f32 = 0.045;
/// Length of a look past the edge of the cloth.
const REACH: f32 = 0.09;

fn part(sm: &EvaluatedSculptedSubmesh) -> u32 {
    sm.vertices.first().map_or(0, |v| v.part_id)
}

fn is_skin(sm: &EvaluatedSculptedSubmesh) -> bool {
    sm.layer == SubmeshLayer::L3Body && sm.material_id == 7
}

/// Ways to look out of a surface. Anything flatter meets the shade behind the
/// edge of the cloth.
fn ways(normal: Vec3) -> impl Iterator<Item = Vec3> {
    let side = normal.any_orthonormal_vector();
    let up = normal.cross(side);
    let ring = move |count: u32, tilt: f32| {
        (0..count).map(move |k| {
            let (y, x) = (std::f32::consts::TAU * k as f32 / count as f32).sin_cos();
            let (out, level) = tilt.to_radians().sin_cos();
            normal * level + (side * x + up * y) * out
        })
    };
    ring(8, 35.0).chain(ring(12, 62.0))
}

/// Marks the vertices of the skin, or of a layer on it, that the top hides in
/// all of the poses. `poses` are the same figure, `which` is its surface. A
/// single pose proves nothing: a lowered arm is hidden by the chest as well.
pub(super) fn unseen(poses: &[&[EvaluatedSculptedSubmesh]], which: usize) -> Vec<bool> {
    const SHARE: usize = 512;
    let Some(own) = poses.first().and_then(|all| all.get(which)) else {
        return Vec::new();
    };
    let base = part(own) == 284;
    if poses.len() < 2 || !is_skin(own) && !base {
        return Vec::new();
    }
    let mut hidden = vec![true; own.vertices.len()];
    for all in poses {
        let surface = all.iter().find(|sm| {
            (is_skin(sm), part(sm)) == (is_skin(own), part(own))
                && sm.vertices.len() == own.vertices.len()
        });
        let cloth = all.iter().filter(|sm| {
            let id = part(sm);
            (270..=272).contains(&id) || id == 284 && !base
        });
        let faces = cloth.flat_map(|sm| {
            let at = |i: u32| sm.vertices[i as usize].pos;
            let faces = sm.indices.chunks_exact(3);
            faces.map(move |t| ([at(t[0]), at(t[1]), at(t[2])], part(sm), 1.0))
        });
        let faces: Vec<_> = faces.collect();
        let (Some(surface), false) = (surface, faces.is_empty()) else {
            return Vec::new();
        };
        let cloth = Faces::new(faces.into_iter());
        let shut = |v: &EvaluatedVertex, way: Vec3, reach: f32| {
            let ray = Ray::new(v.pos + way * 2e-4, way);
            let hit = |side: f32| cloth.hit(ray, reach, side, |_| true).is_some();
            hit(-1.0) || hit(1.0)
        };
        let below = |v: &EvaluatedVertex, out: Vec3| {
            shut(v, out, NEAR) && ways(out).all(|way| shut(v, way, REACH))
        };
        // Cloth has a wrong side that looks at the body.
        let below = |v: &EvaluatedVertex| below(v, v.normal) || base && below(v, -v.normal);
        let shares: Vec<_> = surface
            .vertices
            .chunks(SHARE)
            .zip(hidden.chunks(SHARE))
            .collect();
        let seen = share_out(&shares, 8, |(vertices, hidden)| {
            let still = vertices.iter().zip(*hidden);
            still
                .map(|(v, hidden)| *hidden && below(v))
                .collect::<Vec<_>>()
        });
        hidden = seen.into_iter().flatten().collect();
    }
    hidden
}
