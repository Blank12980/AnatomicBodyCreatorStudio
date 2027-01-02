use super::{
    CausalDeformParams, CharacterGender, StudioApp, StyleProfile, Vec3, ViewStageMode,
    WorkspaceLayerTab,
};
use studio_ui::diegetic::RegionPreset;

// Whitelists match the visible sliders in each section. Copy from the source
// without modifying live offsets, the current pose, clothing or expression.
macro_rules! copy_fields {
    ($dst:ident, $src:ident, $($field:ident),+ $(,)?) => {$( $dst.$field = $src.$field; )+};
}

fn face_section(dst: &mut CausalDeformParams, src: &CausalDeformParams, sub: u8) {
    let a = &mut dst.face;
    let b = &src.face;
    let skin = &mut dst.face_detail;
    let detail = &src.face_detail;
    match sub {
        0 => {
            copy_fields!(
                dst,
                src,
                head_width,
                head_elongation,
                jaw_width,
                chin_length
            );
            copy_fields!(
                a,
                b,
                forehead_height,
                brow_ridge,
                cheekbone_prominence,
                cheekbone_height,
                cheek_fullness,
                jaw_angle,
                chin_width,
                chin_projection
            );
        }
        1 => {
            copy_fields!(
                a,
                b,
                nose_length,
                nose_projection,
                nose_bridge_height,
                nose_bridge_width,
                nose_bridge_curve,
                nose_tip_size,
                nose_tip_upturn,
                nose_width,
                nostril_flare,
                nostril_height,
                nose_asymmetry
            );
            skin.nose_definition = detail.nose_definition;
        }
        2 => {
            copy_fields!(
                a,
                b,
                eye_size,
                eye_spacing,
                eye_height,
                eye_depth,
                eye_slant,
                eye_openness,
                eyelid_hood,
                iris_size,
                pupil_size
            );
            dst.eye_hue_deg = src.eye_hue_deg;
            dst.motif = src.motif;
            dst.portrait.petals = src.portrait.petals;
            copy_fields!(skin, detail, eye_heterochromia_deg, eye_saturation);
        }
        3 => {
            copy_fields!(
                a,
                b,
                mouth_width,
                mouth_height,
                mouth_protrusion,
                upper_lip_fullness,
                lower_lip_fullness,
                lip_cupids_bow,
                mouth_corners,
                ear_size,
                ear_flare,
                ear_pointed
            );
            copy_fields!(skin, detail, lip_tint_strength, lip_gloss);
        }
        4 => {
            copy_fields!(
                skin,
                detail,
                freckle_pattern,
                freckle_density,
                freckle_intensity,
                freckle_size,
                freckle_spread,
                freckle_warmth,
                freckle_seed,
                mole_preset,
                mole_intensity,
                blush_intensity,
                nose_blush,
                under_eye_shade,
                face_pore_detail,
                face_realism_shading
            );
        }
        5 => {
            copy_fields!(
                a,
                b,
                brow_height,
                brow_arch,
                brow_tilt,
                brow_thickness,
                brow_spacing,
                brow_length
            );
            copy_fields!(skin, detail, brow_color_linear, lip_color_linear);
        }
        6 => {
            dst.motif = src.motif;
            dst.portrait = src.portrait;
            dst.face_motion = Default::default();
        }
        _ => unreachable!("unknown face panel"),
    }
}

impl StudioApp {
    pub(super) fn select_mira(&mut self) {
        self.overrides.rig.gender = CharacterGender::Female;
        self.overrides.rig.style = StyleProfile::Anime;
        self.deform = CausalDeformParams::mira();
        self.skin_preset = 0;
        self.hair_preset = 0;
        self.outfit_preset = 0;
        self.lip_color_preset = 1;
        self.brow_color_preset = 0;
        self.view_mode = ViewStageMode::Single;
        self.peeler = 1.0;
        self.show_xray = false;
        self.show_tension = false;
        self.workspace_tab = WorkspaceLayerTab::L2Muscles;
        self.sub_tabs[WorkspaceLayerTab::L2Muscles as usize] = 0;
        self.reset_temporal_next = true;
    }

    pub(super) fn camellia_body(&mut self) {
        let src = CausalDeformParams::camellia();
        let dst = &mut self.deform;
        copy_fields!(
            dst,
            src,
            height_delta,
            head_size,
            neck_length,
            shoulder_width,
            ribcage_width,
            leg_length,
            thigh_shin_ratio,
            forearm_ratio,
            foot_size,
            stance_in,
            limb_taper,
            muscle_mass,
            chest_muscle,
            arm_muscle,
            core_muscle,
            back_muscle,
            leg_muscle,
            glute_muscle,
            body_fat,
            belly_size,
            waist_fat,
            arm_fat,
            hip_roundness,
            torso_length,
            waist_width,
            pelvis_width,
            thigh_fat,
            glute_volume,
            glute_width,
            bust_size,
            bust_ptosis,
            bust_base_width,
            bust_separation,
            bust_fullness,
            bust_lower_fullness,
            bust_height,
            bust_tail,
            bust_asymmetry,
            bust_firmness,
            glute_lift,
            glute_upper_fullness,
            glute_fold,
            hand_size,
            arm_length
        );
        self.dirty_character = true;
        self.reset_temporal_next = true;
    }

    pub(super) fn focus_hand(&mut self, duration: f32) {
        let Some(center) = self.hero.hand_focus[self.right_hand as usize] else {
            self.status_line = super::tr(
                self.language,
                "Нет кисти для привязки",
                "No hand to attach to",
            )
            .to_owned();
            return;
        };
        self.ensure_single();
        self.camera.fly_to_custom(
            if self.right_hand { -1.27 } else { 1.27 },
            -0.14,
            0.45,
            center,
            duration,
        );
        self.reset_temporal_next = true;
    }

    pub(super) fn whole_face(&mut self, src: &CausalDeformParams) {
        let dst = &mut self.deform;
        copy_fields!(
            dst,
            src,
            head_width,
            head_elongation,
            jaw_width,
            chin_length,
            eye_hue_deg
        );
        dst.motif = src.motif;
        // The round drawn face exists for the female figure only.
        let round = src.design.drawn && self.overrides.rig.gender == CharacterGender::Female;
        dst.design.drawn = round;
        dst.design.adult = src.design.is_drawn() && !round;
        dst.portrait = src.portrait;
        dst.face_motion = Default::default();
        dst.face = src.face.clone();
        dst.face_detail = src.face_detail.clone();
        self.lip_color_preset =
            u8::from(src.face_detail.lip_color_linear == super::LIP_LIN_PRESETS[1]);
        self.brow_color_preset = 0;
        self.dirty_character = true;
        self.reset_temporal_next = true;
        self.status_line =
            super::tr(self.language, "Обновлены черты лица", "Face updated").to_owned();
    }

    pub(super) fn set_region(&mut self, preset: RegionPreset) {
        let tab = self.workspace_tab;
        let sub = self.sub_tabs[tab as usize];
        let src = match preset {
            RegionPreset::Mira => CausalDeformParams::mira(),
            RegionPreset::Canon => CausalDeformParams::default(),
            RegionPreset::SoftGlutes => CausalDeformParams {
                glute_volume: 0.60,
                glute_lift: -0.12,
                glute_width: 0.23,
                glute_upper_fullness: -0.13,
                glute_fold: 0.23,
                hip_roundness: 0.44,
                ..Default::default()
            },
            RegionPreset::AthleticGlutes => CausalDeformParams {
                glute_volume: 0.30,
                glute_lift: 0.38,
                glute_width: 0.07,
                glute_upper_fullness: 0.37,
                glute_fold: 0.45,
                glute_muscle: 0.53,
                hip_roundness: 0.09,
                ..Default::default()
            },
        };
        let dst = &mut self.deform;
        match (tab, sub) {
            (WorkspaceLayerTab::L2Muscles, 0) => {
                copy_fields!(
                    dst,
                    src,
                    bust_size,
                    bust_height,
                    bust_separation,
                    bust_ptosis,
                    bust_fullness,
                    bust_lower_fullness,
                    bust_base_width,
                    bust_tail,
                    bust_asymmetry,
                    bust_firmness
                );
            }
            (WorkspaceLayerTab::L2Muscles, 2) => {
                copy_fields!(
                    dst,
                    src,
                    glute_volume,
                    glute_lift,
                    glute_width,
                    glute_muscle,
                    glute_upper_fullness,
                    glute_fold,
                    hip_roundness
                );
            }
            (WorkspaceLayerTab::Face, _) => {
                face_section(dst, &src, sub);
                if sub == 5 {
                    self.lip_color_preset = u8::from(preset == RegionPreset::Mira);
                    self.brow_color_preset = 0;
                }
            }
            _ => return,
        }
        self.status_line = match preset {
            RegionPreset::Canon => super::tr(self.language, "Раздел сброшен", "Section reset"),
            RegionPreset::Mira => super::tr(
                self.language,
                "Применены настройки Миры",
                "Mira section applied",
            ),
            RegionPreset::SoftGlutes => super::tr(self.language, "Мягкая форма", "Soft shape"),
            RegionPreset::AthleticGlutes => {
                super::tr(self.language, "Спортивная форма", "Athletic shape")
            }
        }
        .to_owned();
        self.dirty_character = true;
        self.reset_temporal_next = true;
    }

    pub(super) fn focus_sculpt(&mut self, angle: u8) {
        let glutes = self.sub_tabs[WorkspaceLayerTab::L2Muscles as usize] == 2;
        let h = self.hero.total_height_m;
        let y = if glutes { 0.531 } else { 0.722 };
        let yaw = match (glutes, angle) {
            (false, 0) => 0.0,
            (false, 1) => 0.73,
            (true, 0) => std::f32::consts::PI,
            (true, 1) => std::f32::consts::PI - 0.73,
            _ => std::f32::consts::FRAC_PI_2,
        };
        let duration = if self.capture_plan.is_some() {
            0.0
        } else {
            0.36
        };
        self.camera.fly_to_custom(
            yaw,
            0.035,
            h * 0.90,
            Vec3::new(0.0, h * y, if glutes { -0.035 } else { 0.045 }),
            duration,
        );
        self.reset_temporal_next = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{HeavyJobResult, WindowHint};
    use studio_schema::{AppScreen, BustPreset, FacialExpressionPreset, StudioOverrideBundle};
    use studio_ui::diegetic::{fitting::ATLAS_PAGE, CLOSET_PAGE};
    use studio_ui::{SliderId, UiAction};

    #[test]
    fn inspection_does_not_edit_the_hero_or_force_a_mesh_rebuild() {
        let mut app = StudioApp::new(
            StudioOverrideBundle::default(),
            false,
            false,
            Some(1),
            None,
            WindowHint {
                x: None,
                y: None,
                width: 1024,
                height: 640,
            },
        );
        app.apply_action(UiAction::ApplyPreset("female_mira"), 0.0);
        let original = app.deform.clone();
        app.dirty_mesh = false;
        app.hovered_hit = Some((2, 1));
        app.active_slider = Some((2, 1, SliderId::Divider, 0.25, 0.75));
        app.toggle_preview();
        assert!(app.preview && app.hovered_hit.is_none() && app.active_slider.is_none());
        app.toggle_preview();
        assert!(!app.preview);
        app.apply_action(UiAction::ToggleXray, 0.0);
        app.apply_action(UiAction::SelectLayer(studio_schema::UxStage::Muscles3), 0.0);
        app.apply_action(UiAction::ToggleTension, 0.0);
        app.apply_action(UiAction::SetSlider(SliderId::Divider, 0.25, 0.75), 0.8);
        app.apply_action(
            UiAction::SetSlider(SliderId::LightAzimuth, -180.0, 180.0),
            0.25,
        );
        app.apply_action(UiAction::SetStyle(StyleProfile::Real), 0.0);
        assert!(app.show_xray && app.show_tension);
        assert!((app.divider - 0.65).abs() < 0.0001);
        assert_eq!(app.peeler, 0.48);
        assert_eq!(app.light_azimuth_deg, -90.0);
        assert_eq!(app.deform, original);
        assert!(!app.dirty_mesh && !app.dirty_character && app.active_loader.is_none());
        app.apply_action(UiAction::SetViewMode(ViewStageMode::Triad), 0.0);
        assert!(!app.show_xray);
        app.apply_action(UiAction::SelectLayer(studio_schema::UxStage::Look5), 0.0);
        assert_eq!(app.view_mode, ViewStageMode::Single);
        assert_eq!(app.peeler, 1.0);
        app.apply_action(UiAction::ApplyPreset("female_mira"), 0.0);
        assert_eq!(app.divider, 0.5);
        assert!(!app.show_tension);
    }

    #[test]
    fn uploaded_indices_and_draw_ranges_must_match_even_for_equal_vertex_counts() {
        let mut mesh = studio_render::StudioSceneMesh {
            vertices: vec![studio_math::GpuVertex::default(); 3],
            indices: vec![0, 1, 2],
            layer_ranges: None,
        };
        let cached = crate::app::UploadedTopology {
            vertices: 3,
            indices: mesh.indices.clone(),
            ranges: None,
        };
        mesh.vertices[1].position[2] = 0.12;
        assert!(cached.matches(&mesh));
        mesh.indices.swap(1, 2);
        assert!(!cached.matches(&mesh));
        mesh.indices.swap(1, 2);
        mesh.layer_ranges = Some(studio_rhi::SceneLayerRanges::default());
        assert!(!cached.matches(&mesh));
    }

    #[test]
    fn atelier_builds_a_look_non_destructively_from_individual_actions() {
        use studio_anatomy::blender_asset::atelier::{Digit, Garment, Motif};
        let mut app = StudioApp::new(
            StudioOverrideBundle::default(),
            false,
            false,
            Some(1),
            None,
            WindowHint {
                x: None,
                y: None,
                width: 1024,
                height: 640,
            },
        );
        app.apply_action(UiAction::ApplyPreset("female_camellia"), 0.);
        assert_eq!(app.deform, CausalDeformParams::camellia());
        assert_eq!(app.sub_tabs[app.workspace_tab as usize], 2);
        app.apply_action(UiAction::ToggleGarment(Garment::Hat), 0.);
        assert!(!app.deform.wears(Garment::Hat));
        assert!(app.deform.wears(Garment::Jacket));
        assert_eq!(app.deform.outfit_style, CausalDeformParams::BLACK_UNDERWEAR);
        app.apply_action(UiAction::ToggleGarment(Garment::Hat), 0.);
        assert_eq!(app.deform, CausalDeformParams::camellia());
        app.apply_action(UiAction::SetOutfitStyle(1), 0.);
        app.apply_action(UiAction::ToggleGarment(Garment::BootLeft), 0.);
        app.apply_action(UiAction::EditHand(true), 0.);
        app.apply_action(UiAction::ClearHand, 0.);
        app.apply_action(UiAction::ToggleRing(Digit::Ring), 0.);
        app.apply_action(UiAction::TogglePolish, 0.);
        app.apply_action(UiAction::TogglePhalanx, 0.);
        app.apply_action(UiAction::SetSlider(SliderId::GemSize, 0., 1.), 0.23);
        assert_ne!(app.deform.wardrobe.hands[0], app.deform.wardrobe.hands[1]);
        let right = app.deform.wardrobe.hands[1];
        assert!(right.rings[3] && right.second && right.polish);
        assert_eq!(right.gem, 0.23);
        app.apply_action(UiAction::CopyHand, 0.);
        assert_eq!(app.deform.wardrobe.hands, [right; 2]);
        let before = app.deform.clone();
        app.apply_action(UiAction::SetMotif(Motif::Star), 0.);
        for id in [
            SliderId::PortraitProfile,
            SliderId::PortraitOval,
            SliderId::StanceIn,
            SliderId::LimbTaper,
        ] {
            app.apply_action(UiAction::SetSlider(id, 0., 1.), 0.23);
        }
        assert_eq!(app.deform.portrait.profile, 0.23);
        assert_eq!(app.deform.portrait.oval, 0.23);
        assert_eq!(app.deform.stance_in, 0.23);
        assert_eq!(app.deform.limb_taper, 0.23);
        app.deform.foot_size = 0.;
        app.deform.glute_lift = 0.;
        app.deform.leg_length = 0.;
        app.apply_action(UiAction::CamelliaBody, 0.);
        assert_eq!(app.deform.motif, Motif::Star);
        assert_eq!(app.deform.portrait.oval, 0.23);
        assert_eq!(app.deform.stance_in, before.stance_in);
        app.deform.head_size = 0.;
        assert_eq!(app.deform.leg_length, before.leg_length);
        app.apply_action(UiAction::CamelliaFace, 0.);
        assert_eq!(app.deform, before);
        app.apply_action(UiAction::SetOutfitStyle(2), 0.);
        assert_eq!(app.deform.wardrobe.pieces, [false; 7]);
        assert_eq!(app.deform.wardrobe.hands, [right; 2]);
    }
    #[test]
    fn astra_menu_and_outfit_actions_keep_the_character_editable() {
        let mut app = StudioApp::new(
            StudioOverrideBundle::default(),
            false,
            false,
            Some(1),
            None,
            WindowHint {
                x: None,
                y: None,
                width: 1024,
                height: 640,
            },
        );
        app.overrides.rig.gender = CharacterGender::Male;
        app.apply_action(UiAction::ApplyPreset("female_astra"), 0.);
        let mut expected = CausalDeformParams::astra();
        assert_eq!(app.deform, expected);
        assert_eq!(app.overrides.rig.gender, CharacterGender::Female);
        assert_eq!(app.overrides.rig.style, StyleProfile::Anime);
        assert_eq!(app.workspace_tab, WorkspaceLayerTab::L3Appearance);
        assert_eq!(app.sub_tabs[app.workspace_tab as usize], 1);
        for style in [0, 1, CausalDeformParams::ASTRA] {
            app.apply_action(UiAction::SetOutfitStyle(style), 0.);
            expected.outfit_style = style;
            assert_eq!(app.deform, expected);
        }
        app.apply_action(UiAction::SelectGender(CharacterGender::Male), 0.);
        assert_eq!(app.deform.outfit_style, 1);
    }

    #[test]
    fn bust_actions_work_on_all_ready_looks() {
        let hint = WindowHint {
            x: None,
            y: None,
            width: 1024,
            height: 640,
        };
        let bundle = StudioOverrideBundle::default();
        let mut app = StudioApp::new(bundle, false, false, Some(1), None, hint);
        let edits = [
            UiAction::SetBust(BustPreset::Large),
            UiAction::SetRegion(RegionPreset::Mira),
            UiAction::SetSlider(SliderId::BustSize, -0.9, 1.5),
            UiAction::SetSlider(SliderId::BustTail, 0.0, 1.0),
            UiAction::SetSlider(SliderId::BustFirmness, -1.0, 1.0),
        ];
        for look in ["female_astra", "female_camellia"] {
            app.apply_action(UiAction::ApplyPreset(look), 0.0);
            app.workspace_tab = WorkspaceLayerTab::L2Muscles;
            app.sub_tabs[WorkspaceLayerTab::L2Muscles as usize] = 0;
            for action in edits {
                let before = app.deform.clone();
                app.apply_action(action, 0.8);
                assert_ne!(app.deform, before, "{look}: {action:?}");
            }
        }
        app.apply_action(
            UiAction::Illustrate(studio_anatomy::blender_asset::couture::Scheme::Peony),
            0.0,
        );
        app.apply_action(UiAction::SetBust(BustPreset::Large), 0.0);
        assert_eq!(app.deform.bust_preset(), Some(BustPreset::Large));
        // Borrowing facial measurements keeps the body controls available.
        app.apply_action(UiAction::ApplyPreset("female_mira"), 0.0);
        app.apply_action(UiAction::SetSlider(SliderId::BustAsymmetry, -1.0, 1.0), 0.8);
        let adult = app.deform.clone();
        assert!((adult.bust_asymmetry - 0.6).abs() < 1e-5);
        app.apply_action(UiAction::AstraFace, 0.0);
        app.apply_action(UiAction::SetBust(BustPreset::Large), 0.0);
        assert_eq!(app.deform.bust_preset(), Some(BustPreset::Large));
        app.apply_action(UiAction::MiraFace, 0.0);
        assert_eq!(app.deform.face, adult.face);
        assert_eq!(app.deform.bust_preset(), Some(BustPreset::Large));
    }

    #[test]
    fn small_adult_body_stays_editable_in_the_app() {
        let mut app = StudioApp::new(
            StudioOverrideBundle::default(),
            false,
            false,
            Some(1),
            None,
            WindowHint {
                x: None,
                y: None,
                width: 1024,
                height: 640,
            },
        );
        app.apply_action(UiAction::ApplyPreset("female_mira"), 0.0);
        app.deform.height_delta = -0.2;
        app.deform.head_size = 0.2;
        app.deform.shoulder_width = -0.4;
        app.deform.face.eye_size = 0.45;
        app.workspace_tab = WorkspaceLayerTab::L2Muscles;
        app.sub_tabs[WorkspaceLayerTab::L2Muscles as usize] = 0;

        app.apply_action(UiAction::SetBust(BustPreset::Large), 0.0);
        assert_eq!(app.deform.bust_preset(), Some(BustPreset::Large));
        app.apply_action(UiAction::SetSlider(SliderId::BustAsymmetry, -1.0, 1.0), 0.8);
        assert!((app.deform.bust_asymmetry - 0.6).abs() < 1e-5);
    }

    #[test]
    fn illustrated_look_is_built_edited_and_exported_from_the_panel() {
        use studio_anatomy::blender_asset::atelier::Garment;
        use studio_anatomy::blender_asset::couture::{Pattern, Scheme};
        let mut app = StudioApp::new(
            StudioOverrideBundle::default(),
            false,
            false,
            Some(1),
            None,
            WindowHint {
                x: None,
                y: None,
                width: 1024,
                height: 640,
            },
        );
        app.apply_action(UiAction::SelectGender(CharacterGender::Male), 0.);
        app.apply_action(UiAction::TogglePaintedCut, 0.);
        assert!(!app.deform.wardrobe.painted);
        // His features are drawn on his own head, never on the round one.
        for drawn in [true, false, true] {
            let design = app.deform.design;
            assert_eq!((design.adult, design.drawn), (drawn, false));
            app.apply_action(UiAction::ToggleDrawnFace, 0.);
        }
        app.apply_action(UiAction::Illustrate(Scheme::Iris), 0.);
        let whole = CausalDeformParams::illustrated(Scheme::Iris);
        assert_eq!(app.deform, whole);
        assert_eq!(app.overrides.rig.gender, CharacterGender::Female);
        assert_eq!(app.screen, AppScreen::Workspace);
        assert_eq!(app.sub_tabs[app.workspace_tab as usize], 5);
        app.apply_action(UiAction::SelectSubTab(u8::MAX), 0.);
        assert_eq!(app.sub_tabs[app.workspace_tab as usize], ATLAS_PAGE);
        app.apply_action(UiAction::SelectSubTab(CLOSET_PAGE), 0.);
        assert_eq!(app.sub_tabs[app.workspace_tab as usize], CLOSET_PAGE);

        let maple = Scheme::Maple;
        for (hair, scheme) in [(true, maple), (false, Scheme::Lotus)] {
            app.apply_action(UiAction::SetScheme { hair, scheme }, 0.);
        }
        app.apply_action(UiAction::SetPattern(Pattern::Lotus), 0.);
        app.apply_action(UiAction::SetSlider(SliderId::HairTips, 0., 1.), 0.25);
        let design = app.deform.design;
        assert_eq!((design.hair, design.cloth), (maple, Scheme::Lotus));
        assert_eq!((design.pattern, design.tips), (Pattern::Lotus, 0.25));
        app.apply_action(UiAction::ToggleGarment(Garment::Hat), 0.);
        assert!(app.deform.painted_cut() && !app.deform.wears(Garment::Hat));
        app.apply_action(UiAction::TogglePaintedCut, 0.);
        assert!(!app.deform.painted_cut() && !app.deform.wears(Garment::Hat));
        app.apply_action(UiAction::TogglePaintedCut, 0.);
        app.apply_action(UiAction::ToggleGarment(Garment::Hat), 0.);
        assert_eq!(app.deform.outfit_style, CausalDeformParams::COUTURE);
        assert_eq!(app.deform.wardrobe, whole.wardrobe);

        // Another face brings the drawing that suits it and leaves the rest.
        app.apply_action(UiAction::MiraFace, 0.);
        assert!(app.deform.design.adult && !app.deform.design.drawn);
        assert_eq!(app.deform.design.cloth, Scheme::Lotus);
        app.apply_action(UiAction::ToggleDrawnFace, 0.);
        assert!(!app.deform.design.is_drawn());
        app.apply_action(UiAction::CamelliaFace, 0.);
        assert!(app.deform.design.drawn && !app.deform.design.adult);

        app.active_loader = None;
        let path = std::env::temp_dir().join(format!("abcs_panel_{}.glb", std::process::id()));
        app.export_figure(path.clone());
        let job = app.active_loader.take().unwrap();
        let timeout = std::time::Duration::from_secs(120);
        let HeavyJobResult::Exported(done) = job.rx.recv_timeout(timeout).unwrap() else {
            panic!("export job expected");
        };
        let line = done.unwrap();
        assert!(line.contains("bones"), "{line}");
        assert!(std::fs::read(&path).unwrap().starts_with(b"glTF"));
        std::fs::remove_file(path).unwrap();

        app.apply_action(UiAction::SelectGender(CharacterGender::Male), 0.);
        assert_eq!(app.deform.outfit_style, 1);
        assert!(!app.deform.painted_cut() && !app.deform.design.drawn);
        assert!(app.deform.design.adult);
    }

    #[test]
    fn portrait_transfer_does_not_replace_pose_wardrobe_or_body() {
        let mut app = StudioApp::new(
            StudioOverrideBundle::default(),
            false,
            false,
            Some(1),
            None,
            WindowHint {
                x: None,
                y: None,
                width: 1280,
                height: 800,
            },
        );
        app.deform = CausalDeformParams::mira();
        app.deform.hair_style = 2;
        app.deform.eye_pitch_deg = -7.;
        app.deform.jaw_open = 0.22;
        app.deform.expression_preset = FacialExpressionPreset::Happy;
        let before = app.deform.clone();
        app.apply_action(UiAction::SelectWorkspaceTab(WorkspaceLayerTab::Face), 0.);
        app.apply_action(UiAction::SelectSubTab(6), 0.);
        assert_eq!(app.sub_tabs[WorkspaceLayerTab::Face as usize], 6);
        app.apply_action(UiAction::AstraFace, 0.);
        let astra = CausalDeformParams::astra();
        assert_eq!(app.deform.portrait, astra.portrait);
        assert_eq!(app.deform.face, astra.face);
        assert_eq!(app.deform.face_detail, astra.face_detail);
        assert_eq!(app.deform.eye_hue_deg, astra.eye_hue_deg);
        assert_eq!(app.deform.waist_width, before.waist_width);
        assert_eq!(app.deform.outfit_style, before.outfit_style);
        assert_eq!(app.deform.hair_style, before.hair_style);
        assert_eq!(app.deform.eye_pitch_deg, before.eye_pitch_deg);
        assert_eq!(app.deform.jaw_open, before.jaw_open);
        assert_eq!(app.deform.expression_preset, before.expression_preset);
        app.apply_action(UiAction::SetSlider(SliderId::PortraitCompact, 0., 1.), 0.33);
        assert_eq!(app.deform.portrait.compact, 0.33);
        app.apply_action(UiAction::SetRegion(RegionPreset::Canon), 0.);
        assert_eq!(app.deform.portrait, Default::default());
        assert_eq!(app.deform.face, astra.face);
        app.apply_action(UiAction::MiraFace, 0.);
        assert_eq!(app.deform, before);
    }

    #[test]
    fn mira_and_section_actions_preserve_unrelated_settings() {
        let hint = WindowHint {
            x: None,
            y: None,
            width: 1024,
            height: 640,
        };
        let mut app = StudioApp::new(
            StudioOverrideBundle::default(),
            false,
            false,
            Some(1),
            None,
            hint,
        );
        app.overrides.rig.gender = CharacterGender::Male;
        app.apply_action(UiAction::ApplyPreset("female_mira"), 0.0);
        let mira = CausalDeformParams::mira();
        assert_eq!(app.deform, mira);
        assert_eq!(app.overrides.rig.gender, CharacterGender::Female);
        assert_eq!(app.overrides.rig.style, StyleProfile::Anime);
        assert!(app.hero.total_height_m > 1.7);
        assert_eq!(app.deform.outfit_style, CausalDeformParams::BLACK_UNDERWEAR);
        app.apply_action(UiAction::SelectSubTab(2), 0.0);
        app.apply_action(UiAction::SetSlider(SliderId::GluteFold, -1.0, 1.0), 0.95);
        assert!((app.deform.glute_fold - 0.9).abs() < 1e-5);
        app.apply_action(UiAction::SetRegion(RegionPreset::AthleticGlutes), 0.0);
        assert!(app.deform.glute_muscle > mira.glute_muscle);
        app.apply_action(UiAction::SetRegion(RegionPreset::SoftGlutes), 0.0);
        assert!(app.deform.glute_lift < mira.glute_lift);
        app.apply_action(UiAction::SetRegion(RegionPreset::Mira), 0.0);
        assert_eq!(app.deform, mira);
        app.apply_action(UiAction::SelectSubTab(0), 0.0);
        app.apply_action(UiAction::SetBust(BustPreset::Small), 0.0);
        assert_eq!(app.deform.bust_preset(), Some(BustPreset::Small));
        assert_eq!(app.deform.bust_lower_fullness, 0.0);
        app.apply_action(UiAction::SetSlider(SliderId::BustBaseWidth, -1.0, 1.0), 0.0);
        assert_eq!(app.deform.bust_preset(), None);
        app.apply_action(UiAction::SetRegion(RegionPreset::Mira), 0.0);
        assert_eq!(app.deform, mira);
        app.apply_action(UiAction::SelectWorkspaceTab(WorkspaceLayerTab::Face), 0.0);
        app.deform.hair_style = 1;
        app.deform.expression_preset = FacialExpressionPreset::Wink;
        app.deform.head_yaw_deg = 14.0;
        app.deform.outfit_style = 2;
        let expected = app.deform.clone();
        for sub in 0..=5 {
            app.apply_action(UiAction::SelectSubTab(sub), 0.0);
            app.apply_action(UiAction::SetRegion(RegionPreset::Canon), 0.0);
            assert_ne!(app.deform, expected);
            if sub == 2 {
                assert_eq!(
                    app.deform.eye_hue_deg,
                    CausalDeformParams::default().eye_hue_deg
                );
                assert_eq!(app.deform.face.nose_width, expected.face.nose_width);
            }
            app.apply_action(UiAction::SetRegion(RegionPreset::Mira), 0.0);
            assert_eq!(app.deform, expected);
        }
        app.apply_action(UiAction::ResetFace, 0.0);
        assert_eq!(app.deform.face, Default::default());
        app.apply_action(UiAction::MiraFace, 0.0);
        assert_eq!(app.deform, expected);
    }
}
