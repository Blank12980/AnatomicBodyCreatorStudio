pub mod attributes;
pub mod blender_asset;
pub mod face_sculpt;
pub mod muscles;
pub mod skin;
pub mod slices;
pub mod soft_tissue_types;

pub use attributes::{
    build_anime_eyes_mesh, build_causal_outfit, build_hairstyle, build_outfit, AttributeMesh,
    HairStrandChain, HairstyleAsset, OutfitAsset,
};
pub use blender_asset::{
    deform_sculpted_character, ActionPose, AssetLoadError, BoneRole, CausalDeformParams,
    CharacterLandmarks, EvaluatedSculptedCharacter, EvaluatedSculptedSubmesh, EvaluatedVertex,
    MuscleRegion, Reach, SculptedBone, SculptedCharacterAsset, SculptedSubmesh, SculptedVertex,
    StumpDeltaSet, SubmeshLayer,
};
pub use face_sculpt::{
    apply_face_archetype_preset, classify_expression_ink, compute_ear_mask,
    evaluate_body_face_sculpt, evaluate_expression_blush, evaluate_eyeball_sculpt,
    evaluate_hair_forehead_sculpt, evaluate_ink_face_sculpt, evaluate_teeth_tongue_sculpt,
    extract_face_landmarks_and_uvs, FaceLandmarks, FaceUvAnchors, InkPartKind,
};
pub use muscles::{
    build_muscle_specs, ellipsoid_volume, evaluate_muscles, evaluate_soft_tissues,
    muscle_limb_slot, EvaluatedMuscle, EvaluatedSoftTissue, MuscleGroupSpec, SoftTissueParams,
};
pub use skin::{
    apply_causal_layers_to_skin, build_canonical_skin_mesh, compute_causal_hashes,
    cpu_skin_fascia_reference, make_symmetric_ring12, subdivide_catmull_clark_pure_quad,
    AppearanceHashInput, CanonicalSkinMesh, CanonicalTopologyStats, CausalHashes,
    FacialMorphTarget, SkinAppearanceParams, SurfaceTransferProfile,
};
pub use slices::{compute_horizontal_slice, HorizontalSliceContour};
pub use soft_tissue_types::{SoftLobeOffset, SoftTissueFrameOffsets};

#[cfg(test)]
mod tests {
    use super::*;
    use studio_rig::{evaluate_skeleton, ParamGraph, PoseControls};
    use studio_schema::{DraftingSliceLevel, HairstylePreset, OutfitPreset, StyleProfile};

    #[test]
    fn muscles_preserve_volume_across_full_rom() {
        let params = ParamGraph::new_for_style(StyleProfile::Anime);
        let bind = evaluate_skeleton(&params, &PoseControls::from_preset_name("T-Pose"));
        let specs = build_muscle_specs(&bind);
        assert!(
            (20..=30).contains(&specs.len()),
            "expected 20..30 muscle groups, got {}",
            specs.len()
        );
        for flex in [0.0_f32, 35.0, 90.0, 142.0] {
            let pose = PoseControls {
                right_elbow_flex_deg: flex,
                left_shoulder_abduction_deg: flex * 0.9,
                ..PoseControls::default()
            };
            let skel = evaluate_skeleton(&params, &pose);
            let evaluated = evaluate_muscles(&specs, &skel, 1.0);
            for m in &evaluated {
                assert!(
                    m.volume_delta_ratio <= 0.01,
                    "muscle {} volume drift {} exceeded 1%",
                    m.id,
                    m.volume_delta_ratio
                );
            }
        }
    }

    #[test]
    fn canonical_skin_is_pure_quad_watertight_symmetric_and_invariant() {
        let p_anime = ParamGraph::new_for_style(StyleProfile::Anime);
        let bind = evaluate_skeleton(&p_anime, &PoseControls::from_preset_name("T-Pose"));
        let specs = build_muscle_specs(&bind);
        let musc = evaluate_muscles(&specs, &bind, 1.0);
        let skin = build_canonical_skin_mesh(
            &bind,
            &musc,
            SurfaceTransferProfile::for_style(StyleProfile::Anime),
        );
        let stats = skin.audit_topology();
        assert_eq!(stats.tri_count, 0);
        assert_eq!(stats.ngon_count, 0);
        assert_eq!(stats.non_manifold_edges, 0);
        assert_eq!(stats.uv_overlap_islands, 0);
        assert!(
            stats.max_symmetry_error < 1e-3,
            "symmetry error too large: {}",
            stats.max_symmetry_error
        );
        assert_eq!(skin.morph_targets.len(), 7);

        // Regression: all watertight shells must have strictly positive signed volume (outward winding).
        let tris = skin.triangulated_indices();
        let mut signed_vol = 0.0_f32;
        for tri in tris.chunks_exact(3) {
            let p0 = skin.positions[tri[0] as usize];
            let p1 = skin.positions[tri[1] as usize];
            let p2 = skin.positions[tri[2] as usize];
            signed_vol += p0.dot(p1.cross(p2)) / 6.0;
        }
        assert!(
            signed_vol > 0.03,
            "canonical skin signed volume must be > 0.03 m^3 (outward winding), got {signed_vol}"
        );

        // Vertex IDs, quads, and UVs remain identical across 5 extreme proportion presets.
        for h in [1.45_f32, 1.58, 1.72, 1.85, 1.98] {
            let mut p = ParamGraph::new_for_style(StyleProfile::Real);
            p.height_m = h;
            p.shoulder_width_m = 0.32 + (h - 1.45) * 0.25;
            let s2 = evaluate_skeleton(&p, &PoseControls::from_preset_name("T-Pose"));
            let m2 = evaluate_muscles(&build_muscle_specs(&s2), &s2, 1.0);
            let skin2 = build_canonical_skin_mesh(
                &s2,
                &m2,
                SurfaceTransferProfile::for_style(StyleProfile::Real),
            );
            assert_eq!(skin2.positions.len(), skin.positions.len());
            assert_eq!(skin2.quads, skin.quads);
            assert_eq!(skin2.uvs, skin.uvs);
        }
    }

    #[test]
    fn slices_hairstyles_and_outfit_adapt_cleanly() {
        let p = ParamGraph::new_for_style(StyleProfile::Anime);
        let skel = evaluate_skeleton(&p, &PoseControls::from_preset_name("A-Pose"));
        for lvl in DraftingSliceLevel::ALL {
            let s = compute_horizontal_slice(&skel, lvl);
            assert!(s.perimeter_m > 0.3 && s.width_m > 0.1 && s.contour_xz.len() == 32);
        }
        for hs in HairstylePreset::ALL {
            let hair = build_hairstyle(&skel, hs);
            assert!(!hair.mesh.positions.is_empty());
            assert!(!hair.chains.is_empty());
        }
        let outfit = build_outfit(&skel, OutfitPreset::StudioTunicShorts).unwrap();
        assert!(!outfit.mesh.positions.is_empty());
        assert_eq!(outfit.hem_particles_rest.len(), 12);
        // Regression: verify outward geometric triangle winding matches stored outward normals.
        for tri in outfit.mesh.indices.chunks_exact(3) {
            let p0 = outfit.mesh.positions[tri[0] as usize];
            let p1 = outfit.mesh.positions[tri[1] as usize];
            let p2 = outfit.mesh.positions[tri[2] as usize];
            let geom_n = (p1 - p0).cross(p2 - p0);
            let stored_n = outfit.mesh.normals[tri[0] as usize];
            assert!(
                geom_n.dot(stored_n) > 0.0,
                "outfit triangle winding inverted relative to normal"
            );
        }
        let hair = build_hairstyle(&skel, HairstylePreset::LongStraight);
        // Dome cap occupies first 6*16*6 indices (96 quads * 6).
        for tri in hair.mesh.indices[..6 * 16 * 6].chunks_exact(3) {
            let p0 = hair.mesh.positions[tri[0] as usize];
            let p1 = hair.mesh.positions[tri[1] as usize];
            let p2 = hair.mesh.positions[tri[2] as usize];
            let geom_n = (p1 - p0).cross(p2 - p0);
            let stored_n = hair.mesh.normals[tri[0] as usize];
            assert!(
                geom_n.dot(stored_n) > 0.0,
                "hair dome triangle winding inverted relative to normal"
            );
        }
    }

    #[test]
    fn causal_hashes_soft_tissue_and_catmull_clark_subdivision() {
        let mut p = ParamGraph::new_for_style(StyleProfile::Anime);
        let skel = evaluate_skeleton(&p, &PoseControls::from_preset_name("A-Pose"));
        let specs = build_muscle_specs(&skel);
        let musc = evaluate_muscles(&specs, &skel, 1.0);
        let st_base = evaluate_soft_tissues(&skel, &SoftTissueParams::default());
        let app_base = SkinAppearanceParams::default();
        let look_base = AppearanceHashInput {
            skin: app_base,
            hair_preset: HairstylePreset::LongStraight,
            outfit_preset: OutfitPreset::StudioTunicShorts,
            hair_color_linear: [0.1, 0.1, 0.2, 1.0],
            outfit_color_linear: [0.2, 0.4, 0.4, 1.0],
        };
        let h_base = compute_causal_hashes(&skel, &musc, &st_base, &look_base);

        // L1 change cascades through L1, L2, and L3.
        p.height_m = 1.85;
        let skel_l1 = evaluate_skeleton(&p, &PoseControls::from_preset_name("A-Pose"));
        let musc_l1 = evaluate_muscles(&build_muscle_specs(&skel_l1), &skel_l1, 1.0);
        let st_l1 = evaluate_soft_tissues(&skel_l1, &SoftTissueParams::default());
        let h_l1 = compute_causal_hashes(&skel_l1, &musc_l1, &st_l1, &look_base);
        assert_ne!(h_l1.l1, h_base.l1);
        assert_ne!(h_l1.l2, h_base.l2);
        assert_ne!(h_l1.l3, h_base.l3);

        // L2 change preserves L1 and updates L2 and L3.
        let st_l2 = evaluate_soft_tissues(
            &skel,
            &SoftTissueParams {
                belly_size: 1.2,
                bust_size: 0.9,
                glute_volume: 0.6,
                body_fat: 0.3,
            },
        );
        let h_l2 = compute_causal_hashes(&skel, &musc, &st_l2, &look_base);
        assert_eq!(h_l2.l1, h_base.l1);
        assert_ne!(h_l2.l2, h_base.l2);
        assert_ne!(h_l2.l3, h_base.l3);

        // L3 change preserves L1 and L2 and updates only L3.
        let look_l3 = AppearanceHashInput {
            skin: SkinAppearanceParams {
                skin_thickness_mm: 6.0,
                eye_hue_deg: 280.0,
                ..app_base
            },
            hair_preset: HairstylePreset::TwinTailBob,
            outfit_preset: OutfitPreset::None,
            hair_color_linear: [0.3, 0.2, 0.1, 1.0],
            outfit_color_linear: [0.5, 0.1, 0.1, 1.0],
        };
        let h_l3 = compute_causal_hashes(&skel, &musc, &st_base, &look_l3);
        assert_eq!(h_l3.l1, h_base.l1);
        assert_eq!(h_l3.l2, h_base.l2);
        assert_ne!(h_l3.l3, h_base.l3);

        // Soft-tissue expansion pushes skin forward and Catmull-Clark subdivides 540 -> 2,160 pure quads.
        let mut skin0 = build_canonical_skin_mesh(
            &skel,
            &musc,
            SurfaceTransferProfile::for_style(StyleProfile::Anime),
        );
        let mut skin1 = skin0.clone();
        apply_causal_layers_to_skin(&mut skin0, &skel, &st_base, &app_base);
        apply_causal_layers_to_skin(&mut skin1, &skel, &st_l2, &app_base);
        let max_z0 = skin0
            .positions
            .iter()
            .zip(&skin0.part_ids)
            .filter(|(_, &pid)| pid == 1)
            .map(|(v, _)| v.z)
            .fold(f32::MIN, f32::max);
        let max_z1 = skin1
            .positions
            .iter()
            .zip(&skin1.part_ids)
            .filter(|(_, &pid)| pid == 1)
            .map(|(v, _)| v.z)
            .fold(f32::MIN, f32::max);
        assert!(
            max_z1 > max_z0 + 0.04,
            "belly/bust must expand torso skin forward"
        );

        let sub = subdivide_catmull_clark_pure_quad(&skin1, 1);
        assert_eq!(sub.quads.len(), 540 * 4);
        assert!(sub.normals.iter().all(|n| n.is_finite()));
        let sub_stats = sub.audit_topology();
        assert_eq!(sub_stats.tri_count, 0);
        assert_eq!(sub_stats.ngon_count, 0);
        assert_eq!(sub_stats.non_manifold_edges, 0);
    }
}
