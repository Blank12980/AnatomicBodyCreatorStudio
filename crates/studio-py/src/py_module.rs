// PyO3 #[pymodule] / #[pymethods] macros generate internal CPython FFI unsafe blocks.
#![allow(unsafe_code)]

use std::path::Path;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use studio_anatomy::{
    build_canonical_skin_mesh, build_hairstyle, build_muscle_specs, build_outfit, evaluate_muscles,
    SurfaceTransferProfile,
};
use studio_io::{export_glb_to_path, export_vrm_to_path, ExportCharacterBundle, VrmMetadata};
use studio_rig::{evaluate_skeleton, HumanoidJoint, ParamGraph, PoseControls};
use studio_schema::{HairstylePreset, OutfitPreset, StyleProfile};

/// Headless parametric character session exposed to Blender, Maya, and standalone Python.
#[pyclass]
pub struct CharacterSession {
    params: ParamGraph,
    pose: PoseControls,
    hairstyle: HairstylePreset,
    outfit: OutfitPreset,
}

#[pymethods]
impl CharacterSession {
    #[new]
    #[pyo3(signature = (style="anime"))]
    fn new(style: &str) -> PyResult<Self> {
        let st = match style.trim().to_ascii_lowercase().as_str() {
            "anime" => StyleProfile::Anime,
            "real" => StyleProfile::Real,
            other => {
                return Err(PyValueError::new_err(format!(
                    "unknown style '{other}', expected 'anime' or 'real'"
                )));
            }
        };
        Ok(Self {
            params: ParamGraph::new_for_style(st),
            pose: PoseControls::from_preset_name("T-Pose"),
            hairstyle: HairstylePreset::LongStraight,
            outfit: OutfitPreset::StudioTunicShorts,
        })
    }

    #[pyo3(signature = (height_m=None, head_ratio=None, shoulder_width_m=None, waist_m=None))]
    fn set_proportions(
        &mut self,
        height_m: Option<f32>,
        head_ratio: Option<f32>,
        shoulder_width_m: Option<f32>,
        waist_m: Option<f32>,
    ) {
        if let Some(v) = height_m {
            self.params.height_m = v;
        }
        if let Some(v) = head_ratio {
            self.params.head_ratio = v;
        }
        if let Some(v) = shoulder_width_m {
            self.params.shoulder_width_m = v;
        }
        if let Some(v) = waist_m {
            self.params.waist_m = v;
        }
        self.params.clamp_in_place();
    }

    #[pyo3(signature = (pose_name="T-Pose", elbow_flex_deg=None, shoulder_abduction_deg=None, forearm_twist_deg=None))]
    fn set_pose(
        &mut self,
        pose_name: &str,
        elbow_flex_deg: Option<f32>,
        shoulder_abduction_deg: Option<f32>,
        forearm_twist_deg: Option<f32>,
    ) {
        self.pose = PoseControls::from_preset_name(pose_name);
        if let Some(v) = elbow_flex_deg {
            self.pose.right_elbow_flex_deg = v;
        }
        if let Some(v) = shoulder_abduction_deg {
            self.pose.left_shoulder_abduction_deg = v;
            self.pose.right_shoulder_abduction_deg = v;
        }
        if let Some(v) = forearm_twist_deg {
            self.pose.right_forearm_twist_deg = v;
        }
    }

    #[pyo3(signature = (hairstyle="long_straight", outfit="studio_tunic_shorts"))]
    fn set_attributes(&mut self, hairstyle: &str, outfit: &str) -> PyResult<()> {
        self.hairstyle = match hairstyle.trim().to_ascii_lowercase().as_str() {
            "long_straight" | "long" => HairstylePreset::LongStraight,
            "twin_tail_bob" | "twintail" | "bob" => HairstylePreset::TwinTailBob,
            other => {
                return Err(PyValueError::new_err(format!(
                    "unknown hairstyle '{other}'"
                )));
            }
        };
        self.outfit = match outfit.trim().to_ascii_lowercase().as_str() {
            "none" => OutfitPreset::None,
            "studio_tunic_shorts" | "default" => OutfitPreset::StudioTunicShorts,
            other => return Err(PyValueError::new_err(format!("unknown outfit '{other}'"))),
        };
        Ok(())
    }

    fn summary<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let skel = evaluate_skeleton(&self.params, &self.pose);
        let muscles = evaluate_muscles(&build_muscle_specs(&skel), &skel, self.params.muscle_mass);
        let max_vol_delta = muscles
            .iter()
            .map(|m| m.volume_delta_ratio)
            .fold(0.0_f32, f32::max);
        let skin = build_canonical_skin_mesh(
            &skel,
            &muscles,
            SurfaceTransferProfile::for_style(self.params.style),
        );
        let stats = skin.audit_topology();

        let dict = PyDict::new(py);
        dict.set_item("style", self.params.style.label())?;
        dict.set_item("height_m", self.params.height_m)?;
        dict.set_item("head_ratio", self.params.head_ratio)?;
        dict.set_item("joint_count", HumanoidJoint::COUNT)?;
        dict.set_item("muscle_count", muscles.len())?;
        dict.set_item("max_volume_delta_pct", max_vol_delta * 100.0)?;
        dict.set_item("skin_quad_count", stats.quad_count)?;
        dict.set_item("ngon_count", stats.ngon_count)?;
        dict.set_item("non_manifold_edges", stats.non_manifold_edges)?;
        Ok(dict)
    }

    fn export_glb<'py>(&self, py: Python<'py>, path: &str) -> PyResult<Bound<'py, PyDict>> {
        let bind = evaluate_skeleton(&self.params, &PoseControls::from_preset_name("T-Pose"));
        let muscles = evaluate_muscles(&build_muscle_specs(&bind), &bind, self.params.muscle_mass);
        let skin = build_canonical_skin_mesh(
            &bind,
            &muscles,
            SurfaceTransferProfile::for_style(self.params.style),
        );
        let hair = build_hairstyle(&bind, self.hairstyle);
        let outfit = build_outfit(&bind, self.outfit);
        let bundle = ExportCharacterBundle {
            skeleton: &bind,
            skin: &skin,
            hair: Some((&hair.mesh, &hair.chains)),
            outfit: outfit.as_ref().map(|o| &o.mesh),
            meta: VrmMetadata::default(),
            accent_linear: [0.18, 0.50, 0.37, 1.0],
        };
        let rep = export_glb_to_path(&bundle, Path::new(path))
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        let d = PyDict::new(py);
        d.set_item("byte_len", rep.byte_len)?;
        d.set_item("mesh_count", rep.mesh_count)?;
        d.set_item("joint_count", rep.joint_count)?;
        d.set_item("morph_target_count", rep.morph_target_count)?;
        Ok(d)
    }

    fn export_vrm<'py>(&self, py: Python<'py>, path: &str) -> PyResult<Bound<'py, PyDict>> {
        let bind = evaluate_skeleton(&self.params, &PoseControls::from_preset_name("T-Pose"));
        let muscles = evaluate_muscles(&build_muscle_specs(&bind), &bind, self.params.muscle_mass);
        let skin = build_canonical_skin_mesh(
            &bind,
            &muscles,
            SurfaceTransferProfile::for_style(self.params.style),
        );
        let hair = build_hairstyle(&bind, self.hairstyle);
        let outfit = build_outfit(&bind, self.outfit);
        let bundle = ExportCharacterBundle {
            skeleton: &bind,
            skin: &skin,
            hair: Some((&hair.mesh, &hair.chains)),
            outfit: outfit.as_ref().map(|o| &o.mesh),
            meta: VrmMetadata::default(),
            accent_linear: [0.18, 0.50, 0.37, 1.0],
        };
        let rep = export_vrm_to_path(&bundle, Path::new(path))
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        let d = PyDict::new(py);
        d.set_item("byte_len", rep.byte_len)?;
        d.set_item("mesh_count", rep.mesh_count)?;
        d.set_item("joint_count", rep.joint_count)?;
        d.set_item("vrm_humanoid_bones", rep.vrm_humanoid_bones)?;
        d.set_item("spring_chains", rep.spring_chains)?;
        Ok(d)
    }
}

#[pyfunction]
fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[pymodule]
fn character_studio(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<CharacterSession>()?;
    m.add_function(wrap_pyfunction!(version, m)?)?;
    Ok(())
}
