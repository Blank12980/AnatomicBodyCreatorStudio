use studio_rig::{EvaluatedSkeleton, HumanoidJoint};
use studio_schema::DraftingSliceLevel;

/// Horizontal cross-section slice contour used by Stage 1 Smart Top View and `M2-A2`.
#[derive(Clone, Debug, PartialEq)]
pub struct HorizontalSliceContour {
    pub level: DraftingSliceLevel,
    pub y_level_m: f32,
    pub width_m: f32,
    pub depth_m: f32,
    pub perimeter_m: f32,
    pub contour_xz: Vec<[f32; 2]>,
}

/// Computes an analytical horizontal cross-section loop matching the evaluated skeleton proportions.
#[must_use]
pub fn compute_horizontal_slice(
    skel: &EvaluatedSkeleton,
    level: DraftingSliceLevel,
) -> HorizontalSliceContour {
    let p = &skel.params;
    let curve = p.curve();
    let (y_level_m, rx, rz) = match level {
        DraftingSliceLevel::Shoulders => (
            skel.bind_pos(HumanoidJoint::UpperChest).y + 0.04,
            p.shoulder_width_m * 0.50,
            p.chest_depth_m * 0.44,
        ),
        DraftingSliceLevel::Chest => (
            skel.bind_pos(HumanoidJoint::Chest).y + 0.02,
            p.shoulder_width_m * 0.39 * curve.torso_slender_scale,
            p.chest_depth_m * 0.52,
        ),
        DraftingSliceLevel::Waist => (
            skel.bind_pos(HumanoidJoint::Spine).y,
            (p.waist_m / (2.0 * std::f32::consts::PI)) * 1.18 * curve.waist_taper_bias,
            (p.waist_m / (2.0 * std::f32::consts::PI)) * 0.80 * curve.rib_depth_scale,
        ),
        DraftingSliceLevel::Hips => (
            skel.bind_pos(HumanoidJoint::Hips).y,
            p.hip_width_m * 0.52,
            p.chest_depth_m * 0.48,
        ),
    };

    let segs = 32usize;
    let mut contour_xz = Vec::with_capacity(segs);
    for i in 0..segs {
        let th = (i as f32 / segs as f32) * std::f32::consts::TAU;
        contour_xz.push([th.cos() * rx, th.sin() * rz]);
    }
    let mut perimeter_m = 0.0_f32;
    for i in 0..segs {
        let a = contour_xz[i];
        let b = contour_xz[(i + 1) % segs];
        perimeter_m += ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    }

    HorizontalSliceContour {
        level,
        y_level_m,
        width_m: rx * 2.0,
        depth_m: rz * 2.0,
        perimeter_m,
        contour_xz,
    }
}
