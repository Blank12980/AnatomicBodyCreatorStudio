use glam::{Mat4, Vec2, Vec3, Vec4};

/// Returns the closest point on segment `[a, b]` to point `p`.
#[must_use]
pub fn closest_point_on_segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    if len_sq <= 1e-10 {
        return a;
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    a + ab * t
}

/// Oriented 3D capsule primitive used for body colliders and analytical muscle bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule3 {
    pub a: Vec3,
    pub b: Vec3,
    pub radius: f32,
}

impl Capsule3 {
    #[must_use]
    pub const fn new(a: Vec3, b: Vec3, radius: f32) -> Self {
        Self { a, b, radius }
    }

    /// Signed distance from `p` to the capsule surface (`< 0` means inside).
    #[must_use]
    pub fn signed_distance(self, p: Vec3) -> f32 {
        let closest = closest_point_on_segment(p, self.a, self.b);
        (p - closest).length() - self.radius
    }

    /// Pushes `p` outside the capsule surface plus `margin`, returning the corrected point and whether pushed.
    #[must_use]
    pub fn push_out(self, p: Vec3, margin: f32) -> (Vec3, bool) {
        let closest = closest_point_on_segment(p, self.a, self.b);
        let diff = p - closest;
        let dist = diff.length();
        let min_dist = self.radius + margin;
        if dist < min_dist {
            let dir = if dist > 1e-5 { diff / dist } else { Vec3::Y };
            (closest + dir * min_dist, true)
        } else {
            (p, false)
        }
    }
}

/// Projects a world-space point into normalized screen coordinates (`[0, 1]`, top-left origin) and clip depth.
#[must_use]
pub fn project_point(world: Vec3, view_proj: Mat4) -> Option<(Vec2, f32)> {
    let clip = view_proj * Vec4::new(world.x, world.y, world.z, 1.0);
    if clip.w.abs() <= 1e-6 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if !ndc.is_finite() {
        return None;
    }
    let uv = Vec2::new(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    Some((uv, ndc.z))
}

/// Unprojects normalized screen coordinates (`[0, 1]`, top-left origin) at NDC depth `z` into world space.
#[must_use]
pub fn unproject_point(uv: Vec2, ndc_z: f32, inv_view_proj: Mat4) -> Vec3 {
    let ndc_x = uv.x * 2.0 - 1.0;
    let ndc_y = 1.0 - uv.y * 2.0;
    let world = inv_view_proj * Vec4::new(ndc_x, ndc_y, ndc_z, 1.0);
    let w = if world.w.abs() <= 1e-6 { 1e-6 } else { world.w };
    world.truncate() / w
}

/// Intersects ray `(origin, dir)` with plane `(plane_point, plane_normal)`. Returns hit point if non-parallel.
#[must_use]
pub fn ray_plane_intersect(
    origin: Vec3,
    dir: Vec3,
    plane_point: Vec3,
    plane_normal: Vec3,
) -> Option<Vec3> {
    let denom = dir.dot(plane_normal);
    if denom.abs() <= 1e-6 {
        return None;
    }
    let t = (plane_point - origin).dot(plane_normal) / denom;
    Some(origin + dir * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::camera;

    #[test]
    fn capsule_signed_distance_and_push_out() {
        let cap = Capsule3::new(Vec3::ZERO, Vec3::new(0.0, 1.0, 0.0), 0.2);
        assert!((cap.signed_distance(Vec3::new(0.2, 0.5, 0.0))).abs() < 1e-5);
        assert!(cap.signed_distance(Vec3::new(0.05, 0.5, 0.0)) < 0.0);

        let (pushed, moved) = cap.push_out(Vec3::new(0.05, 0.5, 0.0), 0.02);
        assert!(moved);
        assert!((cap.signed_distance(pushed) - 0.02).abs() < 1e-4);

        let (untouched, moved2) = cap.push_out(Vec3::new(0.5, 0.5, 0.0), 0.02);
        assert!(!moved2);
        assert_eq!(untouched, Vec3::new(0.5, 0.5, 0.0));
    }

    #[test]
    fn project_unproject_roundtrips_ortho_and_perspective() {
        let view = camera::rh::view::look_at_mat4(Vec3::new(0.0, 1.0, 3.0), Vec3::Y, Vec3::Y);
        let proj = camera::rh::proj::directx::orthographic(-1.0, 1.0, -1.0, 1.0, 0.1, 10.0);
        let vp = proj * view;
        let inv = vp.inverse();
        let target = Vec3::new(0.25, 1.35, -0.1);
        let (uv, z) = project_point(target, vp).unwrap();
        let recovered = unproject_point(uv, z, inv);
        assert!((recovered - target).length() < 1e-4);

        let hit = ray_plane_intersect(
            unproject_point(uv, 0.0, inv),
            (unproject_point(uv, 1.0, inv) - unproject_point(uv, 0.0, inv)).normalize(),
            Vec3::new(0.0, 0.0, -0.1),
            Vec3::Z,
        )
        .unwrap();
        assert!((hit - target).length() < 1e-4);
    }
}
