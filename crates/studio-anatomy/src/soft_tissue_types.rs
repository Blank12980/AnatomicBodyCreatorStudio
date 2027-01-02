use studio_math::Vec3;

/// Per-frame anatomical soft-tissue displacement, pendulum rotation, and volume-preserving squash.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoftLobeOffset {
    /// Linear displacement in character local space (meters).
    pub disp_m: Vec3,
    /// Pendulum angular rotation `(pitch_x, yaw_y, roll_z)` in radians.
    pub rot_rad: Vec3,
    /// Volume-preserving vertical squash-stretch (`sy = 1 + squash_y`, `sxz = 1 / sqrt(sy)`).
    pub squash_y: f32,
}

/// Coupled four-lobe soft-tissue dynamic offsets driven by `studio-physics::AnatomicalSoftBodySolver`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SoftTissueFrameOffsets {
    pub breast_l: SoftLobeOffset,
    pub breast_r: SoftLobeOffset,
    pub glute_l: SoftLobeOffset,
    pub glute_r: SoftLobeOffset,
}

impl SoftTissueFrameOffsets {
    /// Maximum displacement magnitude across all four lobes (meters).
    #[must_use]
    pub fn max_disp_len(&self) -> f32 {
        self.breast_l
            .disp_m
            .length()
            .max(self.breast_r.disp_m.length())
            .max(self.glute_l.disp_m.length())
            .max(self.glute_r.disp_m.length())
    }

    /// Maximum absolute change relative to another frame offset snapshot.
    #[must_use]
    pub fn max_delta(&self, other: &Self) -> f32 {
        let lobe_delta = |a: SoftLobeOffset, b: SoftLobeOffset| {
            (a.disp_m - b.disp_m)
                .length()
                .max((a.rot_rad - b.rot_rad).length() * 0.05)
                .max((a.squash_y - b.squash_y).abs() * 0.05)
        };
        lobe_delta(self.breast_l, other.breast_l)
            .max(lobe_delta(self.breast_r, other.breast_r))
            .max(lobe_delta(self.glute_l, other.glute_l))
            .max(lobe_delta(self.glute_r, other.glute_r))
    }
}
