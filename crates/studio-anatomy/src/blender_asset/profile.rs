//! Depth and silhouette controls for the portrait. All offsets are
//! expressed in millimetres in the moving head frame. The eyelid, cornea,
//! iris, line work and oral surfaces travel through the same field.
use super::{smoothstep01, Vec3};

fn ramp(value: f32, from: f32, to: f32) -> f32 {
    smoothstep01((value - from) / (to - from))
}

fn bell(value: f32) -> f32 {
    (-value * value).exp()
}

/// A cubic B-spline keeps both slope and curvature continuous across
/// the forehead, orbit and cheek.
fn section(height: f32) -> Vec3 {
    // Depth controls for the centre line, orbital column and temple.
    // Start two controls below the chin. Extend beyond the brow into
    // the crown, where the displacement fades into the hair attachment.
    const ROWS: [[f32; 3]; 19] = [
        [0., 0., 0.], // -96
        [6., 0., 0.],
        [8., 2., 0.],
        [2., 2., 0.], // -60
        [8.5, 0., -3.],
        [8., -3., -7.],
        [3., -6., -12.], // -24
        [-2., -12., -12.],
        [-4., -14., -11.], // eye line
        [-1., -10., -10.],
        [3., -4., -7.],
        [5., -2., -4.],
        [6.5, -1., -2.], // +48
        [6., 0., -1.],
        [4.8, 1., 0.],
        [2., 0., 0.],
        [0., 0., 0.], // +96
        [0., 0., 0.],
        [0., 0., 0.],
    ];
    let u = (height / 12. + 8.).clamp(1., 16.);
    let i = u as usize;
    let t = u.fract();
    let s = 1. - t;
    let [a, b, c, d] = [i - 1, i, i + 1, i + 2].map(|j| Vec3::from_array(ROWS[j]));
    (a * s.powi(3)
        + b * (4. - 6. * t * t + 3. * t.powi(3))
        + c * (4. - 6. * s * s + 3. * s.powi(3))
        + d * t.powi(3))
        / 6.
}

pub(super) fn reshape(p: Vec3, eye_x: f32) -> Vec3 {
    if p.y <= -126. {
        return Vec3::ZERO;
    }
    let x = p.x.abs();
    let y = p.y;
    let z = p.z;
    let mut d = Vec3::ZERO;
    if z > 0. && y < 96. {
        let r = section(y);
        let side = ramp(x, 0., eye_x);
        let outer = ramp(x, eye_x, eye_x + 32.);
        let mid = r.x + (r.y - r.x) * side;
        let depth = mid + (r.z - mid) * outer;
        let bridge = 10.6 * bell((y + 21.5) / 7.3) * bell(x / 9.5);
        let base = 1.4 * bell((y + 35.) / 6.) * bell(x / 14.);
        let front = ramp(z, 0., 62.);
        d.z += front * (depth + bridge - base);
        d.y += front * 2.7 * bell(x / 17.) * bell((y + 27.) / 15.);
        // Pull the underside of the chin up into the throat, while letting
        // the bony tip sit below the mandibular plane.
        let jaw = ramp(-y, 52., 79.) * ramp(-y, 117., 88.);
        d.y += jaw * ramp(z, 8., 35.) * (14. - 23. * ramp(z, 33., 77.));
        d.y -= ramp(z, 5., 50.) * ramp(-y, 30., 68.) * bell((x - 26.) / 19.) * 1.5;
    }
    // Set the occiput back into a single arc, narrowing towards the nape.
    let rear = ramp(-z, 0., 67.);
    d.z += rear * (9. * bell((y + 12.) / 66.) + 9. * bell((y + 72.) / 42.));
    d.x -= p.x * (0.044 * ramp(y, 15., 92.) + 0.018 * bell((y + 10.) / 32.) * ramp(x, 51., 84.));
    // Keep the ear centred between the brow and nose base as the
    // cheek recedes and the posterior arc is rounded.
    let temple = ramp(x, 56., 81.) * bell((y + 13.) / 39.) * bell(z / 42.);
    d.y += 7.8 * temple - 6. * ramp(y, 64., 139.);
    d.z += 3.8 * temple;
    d * ramp(-y, 126., 94.)
}

// Cache the welded control cage. Quads sharing a UV seam must sample
// the same neighbours. Avoid filtering the aperture, lip rims or ears.
pub(super) fn rings(
    body: &super::SculptedSubmesh,
    lm: &super::FaceLandmarks,
) -> Vec<super::SurfaceRing> {
    let mut adjacent = vec![Vec::new(); body.weld_group_count as usize];
    for q in &body.quads {
        for i in 0..4 {
            let v = q[i] as usize;
            if body.vertices[v].pos.y > lm.eye_l.y - 0.14 {
                adjacent[body.seam_weld_groups[v] as usize].push(q[(i + 1) % 4] as usize);
            }
        }
    }
    let mut rings = Vec::new();
    for (index, v) in body.vertices.iter().enumerate() {
        let neighbors = &adjacent[body.seam_weld_groups[index] as usize];
        if neighbors.len() < 3 {
            continue;
        }
        let x = v.pos.x.abs();
        let y = v.pos.y - lm.eye_l.y;
        let face = ramp(v.pos.z, 0.008, 0.055);
        let eye = ramp(((x - lm.eye_l.x) / 0.034).hypot(y / 0.022), 1., 1.55);
        let lip = ramp(
            (x / (lm.mouth_half_w * 1.15)).hypot((v.pos.y - lm.mouth_y) / 0.008),
            1.,
            1.95,
        );
        let ear = 1. - ramp(x, 0.065, 0.080) * ramp(v.pos.z, 0.025, 0.005);
        let weight = ramp(y, -0.13, -0.105)
            * ramp(y, 0.05, 0.014)
            * ear
            * (1. - face * (1. - eye * lip))
            * ramp(v.pos.z, -0.089, -0.012);
        if weight > 0. {
            rings.push(super::SurfaceRing {
                index,
                neighbors: neighbors.clone(),
                weight,
            });
        }
    }
    rings
}

pub(super) fn fair(
    verts: &mut [super::EvaluatedVertex],
    rings: &[super::SurfaceRing],
    strength: f32,
) {
    let mut changes = Vec::with_capacity(rings.len());
    for _ in 0..6 {
        changes.clear();
        for ring in rings {
            let center = verts[ring.index].pos;
            let mut sum = Vec3::ZERO;
            let mut weights = 0.;
            for &j in &ring.neighbors {
                let delta = verts[j].pos - center;
                let w = 1. / delta.length().max(0.001);
                sum += delta * w;
                weights += w;
            }
            changes.push(sum * (strength * 0.68 * ring.weight / weights));
        }
        for (r, d) in rings.iter().zip(&changes) {
            verts[r.index].pos += *d;
        }
    }
}
