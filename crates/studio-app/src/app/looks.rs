//! Illustrated characters in the studio: the painted atlas on the GPU and the
//! turnaround sheet that renders every ready look and exports its model.
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use studio_anatomy::blender_asset::atelier::Garment;
use studio_anatomy::blender_asset::couture::closet::Outfit;
use studio_anatomy::blender_asset::couture::{Atlas, Scheme};
use studio_anatomy::blender_asset::figure::{Avatar, Figure};
use studio_anatomy::{deform_sculpted_character, CausalDeformParams};
use studio_io::gltf_export::{
    export_assembly_to_path, export_avatar_to_path, export_figure_to_path, VrmMetadata,
};
use studio_math::Vec3;
use studio_rhi_dx12::Dx12SurfaceSession;
use studio_schema::{
    AaMode, AppScreen, CharacterGender, FacialExpressionPreset, MeshDetailLevel, PhysicsMotionMode,
    QualityPreset, StyleProfile, WorkspaceLayerTab,
};
use studio_ui::diegetic::{CLOSET_PAGE, HAIR_PAGE};
use studio_ui::UiAction;
use tracing::info;

use super::hostess::Act;
use super::{tr, LiveMotion, StudioApp};

/// Remembers which drawing is on the GPU. Physics frames never repaint it.
#[derive(Default)]
pub(super) struct PaintedAtlas {
    uploaded: Option<(u32, u32)>,
}

impl PaintedAtlas {
    /// Installs a pre-rendered painted atlas produced on a background boot thread.
    pub(crate) fn install_precomputed(
        &mut self,
        session: &mut Dx12SurfaceSession,
        key: u32,
        size: u32,
        rgba8: Arc<[u8]>,
    ) {
        session.update_painted_atlas(size, rgba8);
        self.uploaded = Some((key, size));
    }

    /// Sliders repaint a half-size atlas while dragging and finish in full.
    pub(super) fn sync(
        &mut self,
        session: &mut Dx12SurfaceSession,
        params: &CausalDeformParams,
        dragging: bool,
    ) {
        if !params.needs_atlas() {
            return;
        }
        let key = Atlas::key(params);
        let sharp = self
            .uploaded
            .is_some_and(|(old, size)| old == key && size == 2048);
        let size = if dragging { 1024 } else { 2048 };
        if sharp || self.uploaded == Some((key, size)) {
            return;
        }
        let atlas = Atlas::render(params, size);
        session.update_painted_atlas(atlas.size, Arc::from(atlas.rgba8));
        self.uploaded = Some((key, size));
    }
}

#[derive(Clone, Copy)]
struct View {
    name: &'static str,
    yaw: f32,
    pitch: f32,
    distance: f32,
    /// Focus height: metres above the eyes for portraits, share of the
    /// standing height for full-length views.
    focus: f32,
    portrait: bool,
    motion: Option<(PhysicsMotionMode, u32)>,
    /// Expression shown without the hat, so the crown is visible too.
    mood: Option<FacialExpressionPreset>,
    /// Hair and hat off: the sculpted head on its own.
    bare: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Model {
    Look(Scheme),
    Everyday(Outfit),
    Mira,
    Astra,
    Camellia,
    Female,
    Male,
}

/// Who stands on the stage of the sheet, and in which style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Subject {
    model: Model,
    real: bool,
}

impl Subject {
    pub fn looks() -> impl Iterator<Item = Self> {
        Scheme::ALL.into_iter().map(|scheme| Self {
            model: Model::Look(scheme),
            real: false,
        })
    }

    /// Accepts the file name stem, for example `peony` or `mira_real`.
    pub fn parse(name: &str) -> Result<Self, String> {
        let looks = Self::looks().map(|s| s.model);
        let everyday = Outfit::ALL.iter().map(|&kind| Model::Everyday(kind));
        let known: Vec<_> = looks
            .chain(everyday)
            .chain([Model::Mira, Model::Astra, Model::Camellia])
            .chain([Model::Female, Model::Male])
            .flat_map(|model| [false, true].map(|real| Self { model, real }))
            .collect();
        let found = known
            .iter()
            .find(|s| s.stem().eq_ignore_ascii_case(name))
            .copied();
        found.ok_or_else(|| {
            let names: Vec<_> = known.iter().map(|s| s.stem()).collect();
            format!("expected one of {}", names.join(", "))
        })
    }

    fn stem(self) -> String {
        let name = match self.model {
            Model::Look(scheme) => format!("{scheme:?}").to_lowercase(),
            Model::Everyday(kind) => format!("{kind:?}").to_lowercase(),
            Model::Mira => "mira".to_owned(),
            Model::Astra => "astra".to_owned(),
            Model::Camellia => "camellia".to_owned(),
            Model::Female => "female".to_owned(),
            Model::Male => "male".to_owned(),
        };
        if self.real {
            name + "_real"
        } else {
            name
        }
    }

    fn params(self) -> CausalDeformParams {
        match self.model {
            Model::Look(scheme) => CausalDeformParams::illustrated(scheme),
            Model::Everyday(kind) => CausalDeformParams::everyday(kind),
            Model::Mira => CausalDeformParams::mira(),
            Model::Astra => CausalDeformParams::astra(),
            Model::Camellia => CausalDeformParams::camellia(),
            Model::Female => super::canon(CharacterGender::Female),
            Model::Male => CausalDeformParams {
                hair_style: 1,
                ..super::canon(CharacterGender::Male)
            },
        }
    }
}

const fn full(name: &'static str, yaw: f32) -> View {
    View {
        name,
        yaw,
        pitch: 0.02,
        distance: 3.35,
        focus: 0.505,
        portrait: false,
        motion: None,
        mood: None,
        bare: false,
    }
}

const fn face(name: &'static str, yaw: f32, distance: f32) -> View {
    View {
        name,
        yaw,
        pitch: 0.0,
        distance,
        focus: 0.0,
        portrait: true,
        motion: None,
        mood: None,
        bare: false,
    }
}

const fn form(name: &'static str, yaw: f32) -> View {
    View {
        bare: true,
        focus: -0.02,
        ..face(name, yaw, 0.78)
    }
}

const VIEWS: [View; 16] = [
    full("front", 0.0),
    full("three_quarter", -0.62),
    full("side", std::f32::consts::FRAC_PI_2),
    full("back", std::f32::consts::PI),
    View {
        motion: Some((PhysicsMotionMode::Run, 42)),
        ..full("run", -0.80)
    },
    View {
        focus: -0.20,
        ..face("bust", -0.28, 1.45)
    },
    face("face", 0.0, 0.72),
    face("face_turn", 0.62, 0.72),
    face("face_side", std::f32::consts::FRAC_PI_2, 0.80),
    View {
        mood: Some(FacialExpressionPreset::Happy),
        ..face("smile", -0.35, 0.80)
    },
    View {
        mood: Some(FacialExpressionPreset::Wink),
        ..face("wink", 0.0, 0.80)
    },
    View {
        mood: Some(FacialExpressionPreset::Angry),
        ..face("angry", 0.3, 0.80)
    },
    View {
        focus: 0.42,
        distance: 1.7,
        portrait: false,
        ..face("hem", 0.35, 1.7)
    },
    form("form", 0.0),
    form("form_turn", 0.62),
    form("form_side", std::f32::consts::FRAC_PI_2),
];

pub fn parse_view(name: &str) -> Result<String, String> {
    let views = VIEWS.iter().map(|v| v.name);
    let names: Vec<_> = views.chain(PAGES.iter().map(Shot::name)).collect();
    if names.contains(&name) {
        return Ok(name.to_owned());
    }
    Err(format!("expected one of {}", names.join(", ")))
}

#[derive(Clone, Copy)]
enum Shot {
    Stage(Subject, View),
    /// One L3 page of the editor with a look on stage.
    Editor(&'static str, Model, u8),
    Screen(&'static str, AppScreen),
    /// The start menu in the middle of a gesture.
    Menu(&'static str, Act),
}

/// Programs for avatars draw them live beside a stream, so the finest meshes
/// of the stage stay in the studio.
fn avatar_detail(stage: MeshDetailLevel) -> MeshDetailLevel {
    match stage {
        MeshDetailLevel::Draft => MeshDetailLevel::Draft,
        _ => MeshDetailLevel::Standard,
    }
}

fn avatar_meta(name: &str) -> VrmMetadata {
    VrmMetadata {
        name: name.to_owned(),
        ..Default::default()
    }
}

const PAGES: [Shot; 19] = [
    Shot::Editor("editor_drawing", Model::Look(Scheme::Lotus), 5),
    Shot::Editor("editor_outfit", Model::Look(Scheme::Iris), 3),
    Shot::Editor("editor_look", Model::Look(Scheme::Maple), 1),
    Shot::Editor("editor_hair", Model::Everyday(Outfit::Street), HAIR_PAGE),
    Shot::Editor("editor_closet", Model::Everyday(Outfit::Smart), CLOSET_PAGE),
    Shot::Editor("editor_emote", Model::Everyday(Outfit::Cozy), 0),
    Shot::Editor("editor_hands", Model::Look(Scheme::Peony), 4),
    Shot::Editor("editor_style", Model::Mira, 2),
    Shot::Screen("editor_presets", AppScreen::Presets),
    Shot::Screen("new_character", AppScreen::NewCharacter),
    Shot::Screen("start_menu", AppScreen::StartMenu),
    Shot::Menu("menu_wave", Act::Wave),
    Shot::Menu("menu_think", Act::Think),
    Shot::Menu("menu_hat", Act::Hat),
    Shot::Menu("menu_hips", Act::Hips),
    Shot::Menu("menu_rings", Act::Rings),
    Shot::Menu("menu_behind", Act::Behind),
    Shot::Menu("menu_cheer", Act::Cheer),
    Shot::Menu("menu_invite", Act::Invite),
];

impl Shot {
    const fn name(&self) -> &'static str {
        match self {
            Self::Stage(_, view) => view.name,
            Self::Editor(name, ..) | Self::Screen(name, _) | Self::Menu(name, _) => name,
        }
    }

    fn file(self) -> String {
        match self {
            Self::Stage(who, view) => format!("{}_{}.png", who.stem(), view.name),
            Self::Editor(..) | Self::Screen(..) | Self::Menu(..) => format!("{}.png", self.name()),
        }
    }
}

pub(super) struct LookSheet {
    dir: PathBuf,
    shots: std::vec::IntoIter<Shot>,
    current: Option<Shot>,
    settled: u32,
}

impl StudioApp {
    /// Dresses the stage in a complete illustrated character.
    pub(super) fn illustrate(&mut self, scheme: Scheme) {
        self.return_to_desk();
        self.motion = LiveMotion::default();
        self.select_mira();
        self.deform = CausalDeformParams::illustrated(scheme);
        self.open_page(5);
        self.trigger_heavy_rebuild(tr(
            self.language,
            "Рисованный образ · сборка персонажа",
            "Illustrated look · assembling character",
        ));
    }

    /// Exports the edited character with its skeleton, weights and drawing.
    pub(super) fn export_figure(&mut self, path: PathBuf) {
        let (gender, params) = self.document();
        let mut params = params.clone();
        let asset = self.asset(gender);
        // The file keeps the chosen pose, not a frame of the simulation.
        params.hair_offsets.clear();
        params.soft_offsets = Default::default();
        params.linea.offsets = Default::default();
        params.linea.cloth = Vec3::ZERO;
        let detail = self.overrides.render.detail_level;

        let reason = tr(
            self.language,
            "Сборка рига и экспорт glTF 2.0 (.glb)...",
            "Building the rig and exporting glTF 2.0 (.glb)...",
        );
        self.spawn_export(reason.to_owned(), move || {
            let figure = Figure::build(&asset, &params, detail);
            export_figure_to_path(&figure, &path)
                .map(|r| {
                    format!(
                        "GLB · {} · {} bones · {} tris",
                        path.display(),
                        r.joints,
                        r.triangles
                    )
                })
                .map_err(|e| e.to_string())
        });
    }

    /// Exports the edited character as an avatar that a person can drive. It
    /// stands in the T-pose, so the pose on the stage does not matter.
    pub(super) fn export_avatar(&mut self, path: PathBuf) {
        let (gender, params) = self.document();
        let params = params.clone();
        let asset = self.asset(gender);
        let detail = avatar_detail(self.overrides.render.detail_level);
        let reason = tr(
            self.language,
            "Аватар для V\u{2011}Tube · сборка VRM 1.0...",
            "Avatar for V\u{2011}Tube · building VRM 1.0...",
        );
        self.spawn_export(reason.to_owned(), move || {
            let avatar = Avatar::build(&asset, &params, detail);
            export_avatar_to_path(&avatar, &avatar_meta("Character"), &path)
                .map(|r| {
                    format!(
                        "VRM · {} · {} bones · {} springs · {} expressions · {} tris",
                        path.display(),
                        r.bones,
                        r.springs,
                        r.expressions,
                        r.triangles
                    )
                })
                .map_err(|e| e.to_string())
        });
    }

    /// Exports the skeleton, the muscles and the skin as they lie in layers.
    pub(super) fn export_assembly(&mut self, path: PathBuf) {
        let (gender, params) = self.document();
        let params = params.clone();
        let asset = self.asset(gender);
        let detail = self.overrides.render.detail_level;
        let reason = tr(
            self.language,
            "Экспорт модели glTF 2.0 (.glb)...",
            "Exporting glTF 2.0 (.glb)...",
        );
        self.spawn_export(reason.to_owned(), move || {
            let model = deform_sculpted_character(&asset, &params, detail);
            export_assembly_to_path(&model, &path)
                .map(|()| format!("GLB · {}", path.display()))
                .map_err(|e| e.to_string())
        });
    }

    /// Puts a complete character in everyday clothes on the stage.
    pub(super) fn meet(&mut self, kind: Outfit) {
        self.return_to_desk();
        self.motion = LiveMotion::default();
        self.select_mira();
        self.deform = CausalDeformParams::everyday(kind);
        self.open_page(CLOSET_PAGE);
        self.trigger_heavy_rebuild(tr(
            self.language,
            "Образ на каждый день · сборка персонажа",
            "Everyday look · assembling character",
        ));
    }

    /// Goes to a page of the third layer.
    fn open_page(&mut self, page: u8) {
        self.workspace_tab = WorkspaceLayerTab::L3Appearance;
        self.sub_tabs[WorkspaceLayerTab::L3Appearance as usize] = page;
        let arriving = self.screen != AppScreen::Workspace;
        self.screen = AppScreen::Workspace;
        if arriving {
            self.fly_camera_for_screen(AppScreen::Workspace, false);
        }
    }

    /// Renders each look from every side into `dir`, exports it, adds the
    /// editor pages and exits. A list of names limits it to those pictures.
    pub fn start_look_sheet(&mut self, dir: PathBuf, who: &[Subject], views: &[String]) {
        let wanted = |name: &str| views.is_empty() || views.iter().any(|v| v == name);
        let mut shots: Vec<_> = who
            .iter()
            .flat_map(|&who| VIEWS.map(|view| (who, view)))
            .filter(|(_, view)| wanted(view.name))
            .map(|(who, view)| Shot::Stage(who, view))
            .collect();
        shots.extend(PAGES.iter().filter(|page| wanted(page.name())));
        self.look_sheet = Some(LookSheet {
            dir,
            shots: shots.into_iter(),
            current: None,
            settled: 0,
        });
        self.desk = None;
        self.screen = AppScreen::Workspace;
        self.overrides.render.quality = QualityPreset::High;
        self.overrides.render.aa_mode = AaMode::Smaa1x;
        self.overrides.render.detail_level = MeshDetailLevel::Ultra;
        self.compose_look_shot();
    }

    /// Returns false when nothing is left to compose.
    fn compose_look_shot(&mut self) -> bool {
        let Some(sheet) = &mut self.look_sheet else {
            return false;
        };
        sheet.settled = 0;
        sheet.current = sheet.shots.next();
        let Some(shot) = sheet.current else {
            return false;
        };
        self.physics_frozen_for_shot = true;
        self.motion = LiveMotion::default();
        let on_stage = matches!(shot, Shot::Stage(..));
        if self.preview != on_stage {
            self.toggle_preview();
        }
        let (who, view) = match shot {
            Shot::Stage(who, view) => (who, view),
            Shot::Editor(_, model, page) => {
                self.workspace_tab = WorkspaceLayerTab::L3Appearance;
                self.sub_tabs[WorkspaceLayerTab::L3Appearance as usize] = page;
                (Subject { model, real: false }, VIEWS[0])
            }
            Shot::Screen(_, screen) => {
                self.apply_action(UiAction::Navigate(screen), 0.0);
                return true;
            }
            Shot::Menu(_, act) => {
                self.apply_action(UiAction::Navigate(AppScreen::StartMenu), 0.0);
                self.pose_heroine(act);
                return true;
            }
        };
        self.overrides.rig.gender = match who.model {
            Model::Male => CharacterGender::Male,
            _ => CharacterGender::Female,
        };
        self.overrides.rig.style = if who.real {
            StyleProfile::Real
        } else {
            StyleProfile::Anime
        };
        self.deform = who.params();
        let hatted = matches!(who.model, Model::Look(_));
        if hatted && (view.bare || view.mood.is_some()) {
            self.deform.toggle_piece(Garment::Hat);
        }
        if view.bare {
            self.deform.hair_style = 0;
        }
        if let Some(mood) = view.mood {
            self.deform.expression_preset = mood;
            self.deform.expression_intensity = 0.9;
        }
        if let Some((mode, frames)) = view.motion {
            self.motion.select(mode);
            for _ in 0..frames {
                self.advance_motion(1.0 / 60.0);
            }
        }
        self.rebuild_sync();
        self.light_azimuth_deg = 32.0;
        let y = if view.portrait {
            self.hero.eye_world_y + view.focus
        } else {
            self.hero.total_height_m * view.focus
        };
        if on_stage {
            let focus = Vec3::new(0.0, y, 0.0);
            self.camera
                .fly_to_custom(view.yaw, view.pitch, view.distance, focus, 0.0);
        } else {
            self.fly_camera_for_screen(AppScreen::Workspace, true);
        }
        self.reset_temporal_next = true;
        true
    }

    /// Returns true after the last shot. Errors stop the sheet.
    pub(super) fn advance_look_sheet(&mut self) -> Result<bool, String> {
        let asset = self.active_asset();
        let (Some(sheet), Some(gpu)) = (&mut self.look_sheet, &mut self.gpu) else {
            return Ok(false);
        };
        if sheet.settled < 4 {
            sheet.settled += 1;
            return Ok(false);
        }
        let Some(shot) = sheet.current else {
            return Ok(true);
        };
        let (w, h, rgba) = gpu
            .session
            .capture_backbuffer_rgba8()
            .map_err(|e| format!("DX12 capture failed: {e}"))?;
        fs::create_dir_all(&sheet.dir)
            .map_err(|e| format!("Create {}: {e}", sheet.dir.display()))?;
        let out = sheet.dir.join(shot.file());
        image::save_buffer(&out, &rgba, w, h, image::ColorType::Rgba8)
            .map_err(|e| format!("Save {}: {e}", out.display()))?;
        info!(file = %out.display(), "Look sheet view saved");
        match shot {
            // The style changes the picture and not the model.
            Shot::Stage(who, view) if view.name == VIEWS[0].name && !who.real => {
                let detail = MeshDetailLevel::Draft;
                let figure = Figure::build(&asset, &self.deform, detail);
                let model = sheet.dir.join(format!("{}.glb", who.stem()));
                let report = export_figure_to_path(&figure, &model).map_err(|e| e.to_string())?;
                info!(file = %model.display(), ?report, "Look sheet model saved");
                let avatar = Avatar::build(&asset, &self.deform, detail);
                let model = sheet.dir.join(format!("{}.vrm", who.stem()));
                let report = export_avatar_to_path(&avatar, &avatar_meta(&who.stem()), &model)
                    .map_err(|e| e.to_string())?;
                info!(file = %model.display(), ?report, "Look sheet avatar saved");
            }
            _ => {}
        }
        Ok(!self.compose_look_shot())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lore_matches_the_studio_models_in_both_styles() {
        use studio_schema::lore::PROJECT;
        let mut seen = std::collections::BTreeSet::new();
        let mut check = |model: &str| {
            assert!(seen.insert(model.to_owned()));
            for name in [model.to_owned(), format!("{model}_real")] {
                assert_eq!(Subject::parse(&name).unwrap().stem(), name);
            }
        };
        for row in PROJECT.body_models.iter().chain(&PROJECT.everyday_looks) {
            check(&row.id);
        }
        for c in &PROJECT.characters {
            if c.outfits.is_empty() {
                check(&c.classic);
            }
            for outfit in &c.outfits {
                check(&outfit.id);
            }
        }
        assert_eq!(seen.len(), Scheme::ALL.len() + Outfit::ALL.len() + 5);
    }

    #[test]
    fn look_and_view_names_round_trip_and_unknown_ones_list_the_choice() {
        assert_eq!(Subject::looks().count(), Scheme::ALL.len());
        for name in [
            "peony",
            "maple_real",
            "mira",
            "mira_real",
            "cozy",
            "evening_real",
            "male",
            "male_real",
        ] {
            assert_eq!(Subject::parse(name).unwrap().stem(), name);
        }
        assert_eq!(Subject::parse("Peony"), Subject::parse("peony"));
        let error = Subject::parse("rose").unwrap_err();
        assert!(error.contains("lotus") && error.contains("mira_real"));

        for name in ["face", "form_side", "start_menu"] {
            assert_eq!(parse_view(name).unwrap(), name);
        }
        let error = parse_view("top").unwrap_err();
        assert!(error.contains("three_quarter") && error.contains("editor_presets"));
        let names: std::collections::BTreeSet<_> = VIEWS
            .iter()
            .map(|v| v.name)
            .chain(PAGES.iter().map(Shot::name))
            .collect();
        assert_eq!(names.len(), VIEWS.len() + PAGES.len());
    }
}
