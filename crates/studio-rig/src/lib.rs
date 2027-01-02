pub mod joints;
pub mod param_graph;
pub mod solver;

pub use joints::{HumanoidJoint, JointId, RomConeLimit};
pub use param_graph::{ParamGraph, ProportionCurve};
pub use solver::{evaluate_skeleton, EvaluatedSkeleton, PoseControls, RomViolation};
use studio_math::Vec3;
use studio_schema::StyleProfile;

/// Legacy/summary descriptor kept compatible with existing callers and manifests.
#[derive(Clone, Debug, PartialEq)]
pub struct SkeletonDescriptor {
    pub name: String,
    pub style: StyleProfile,
    pub height_m: f32,
    pub head_count_ratio: f32,
    pub shoulder_width_m: f32,
    pub pelvis_origin: Vec3,
    pub joint_count: usize,
}

impl From<&EvaluatedSkeleton> for SkeletonDescriptor {
    fn from(skel: &EvaluatedSkeleton) -> Self {
        Self {
            name: skel.params.name.clone(),
            style: skel.params.style,
            height_m: skel.params.height_m,
            head_count_ratio: skel.params.head_ratio,
            shoulder_width_m: skel.params.shoulder_width_m,
            pelvis_origin: skel.posed_pos(HumanoidJoint::Hips),
            joint_count: HumanoidJoint::COUNT,
        }
    }
}

/// Summary metadata for the non-destructive `ParamGraph`.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamGraphMetadata {
    pub parameter_count: usize,
    pub version: u32,
}

impl From<&ParamGraph> for ParamGraphMetadata {
    fn from(g: &ParamGraph) -> Self {
        Self {
            parameter_count: g.parameter_count(),
            version: g.version,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hierarchy_is_acyclic_finite_and_orthogonal_across_extremes() {
        for style in [StyleProfile::Anime, StyleProfile::Real] {
            for h in [1.45_f32, 1.65, 1.95] {
                for hr in [6.0_f32, 7.0, 8.0] {
                    let mut p = ParamGraph::new_for_style(style);
                    p.height_m = h;
                    p.head_ratio = hr;
                    let skel =
                        evaluate_skeleton(&p, &PoseControls::from_preset_name("Action-Test"));
                    assert_eq!(skel.posed_world.len(), HumanoidJoint::COUNT);
                    for j in HumanoidJoint::ALL {
                        if let Some(parent) = j.parent() {
                            assert!(parent.index() < j.index(), "parent must precede child");
                        }
                        let m = skel.posed_world[j.index()];
                        assert!(m.to_cols_array().iter().all(|v| v.is_finite()));
                        // Upper-left 3x3 axes must remain orthonormal.
                        let x = m.x_axis.truncate();
                        let y = m.y_axis.truncate();
                        let z = m.z_axis.truncate();
                        assert!((x.length() - 1.0).abs() < 1e-4);
                        assert!((y.length() - 1.0).abs() < 1e-4);
                        assert!((z.length() - 1.0).abs() < 1e-4);
                        assert!(x.dot(y).abs() < 1e-4);
                        assert!(y.dot(z).abs() < 1e-4);
                    }
                    assert!((skel.bind_pos(HumanoidJoint::Head).y - h).abs() < 0.25);
                }
            }
        }
    }

    #[test]
    fn scapulohumeral_rhythm_forearm_twist_and_rom_clamping() {
        let params = ParamGraph::new_for_style(StyleProfile::Anime);
        let low = evaluate_skeleton(&params, &PoseControls::from_preset_name("A-Pose"));
        let high = evaluate_skeleton(
            &params,
            &PoseControls::from_preset_name("Shoulder-Abduction-120"),
        );
        assert!(high.clavicle_elevation_deg[0] > low.clavicle_elevation_deg[0] + 5.0);
        assert!(high.scapula_rotation_deg[0] > low.scapula_rotation_deg[0] + 5.0);

        let mut bad_pose = PoseControls {
            right_elbow_flex_deg: 210.0,
            left_elbow_flex_deg: -40.0,
            right_forearm_twist_deg: 90.0,
            left_knee_flex_deg: 190.0,
            ..PoseControls::default()
        };
        let clamped = evaluate_skeleton(&params, &bad_pose);
        assert!(clamped.rom_violations.len() >= 3);
        assert!((clamped.right_forearm_twist_split_deg[0] - 40.5).abs() < 0.1);
        assert!((clamped.right_forearm_twist_split_deg[1] - 90.0).abs() < 0.1);

        bad_pose.rom_clamping = false;
        let unclamped = evaluate_skeleton(&params, &bad_pose);
        assert!(unclamped.rom_violations.is_empty());
    }

    #[test]
    fn param_graph_serializes_ron_toml_and_preserves_edits_on_style_switch() {
        let mut g = ParamGraph::new_for_style(StyleProfile::Anime);
        g.height_m = 1.78;
        g.shoulder_width_m = 0.43;
        g.switch_style(StyleProfile::Real);
        assert_eq!(g.height_m, 1.78);
        assert_eq!(g.shoulder_width_m, 0.43);
        assert_eq!(g.style, StyleProfile::Real);

        let ron_s = g.to_ron_string().unwrap();
        assert_eq!(ParamGraph::from_ron_str(&ron_s).unwrap(), g);

        let toml_s = g.to_toml_string().unwrap();
        assert_eq!(ParamGraph::from_toml_str(&toml_s).unwrap(), g);
    }
}
