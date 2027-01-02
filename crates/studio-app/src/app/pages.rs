//! Every slider that a panel offers changes something, whoever is on stage.
//! What has nothing to change is drawn without a track to drag.
use super::*;
use std::collections::HashSet;
use studio_anatomy::blender_asset::couture::closet::Outfit;
use studio_anatomy::blender_asset::couture::{Atlas, Scheme};
use studio_schema::MeshDetailLevel;

/// A kind of character: its name, the way to it and the pages it is made of.
type Role = (
    &'static str,
    &'static [UiAction],
    &'static [(WorkspaceLayerTab, u8, u8)],
);

/// Tab, first page and the page after the last one.
const ALL_PAGES: [(WorkspaceLayerTab, u8, u8); 5] = [
    (WorkspaceLayerTab::L1Skeleton, 0, 2),
    (WorkspaceLayerTab::L2Muscles, 0, 3),
    (WorkspaceLayerTab::Face, 0, 7),
    (WorkspaceLayerTab::L3Appearance, 0, CLOSET_PAGE + 1),
    (WorkspaceLayerTab::PosePhysics, 0, 2),
];

const CAST: [Role; 5] = [
    (
        "female",
        &[
            UiAction::Navigate(AppScreen::NewCharacter),
            UiAction::SelectGender(CharacterGender::Female),
        ],
        &ALL_PAGES,
    ),
    (
        "male",
        &[
            UiAction::Navigate(AppScreen::NewCharacter),
            UiAction::SelectGender(CharacterGender::Male),
        ],
        &ALL_PAGES,
    ),
    (
        "doll",
        &[UiAction::Illustrate(Scheme::Peony)],
        &[
            (WorkspaceLayerTab::L2Muscles, 2, 3),
            (WorkspaceLayerTab::Face, 0, 7),
            (WorkspaceLayerTab::L3Appearance, 2, HAIR_PAGE),
        ],
    ),
    // The costume and the jewellery that are not painted.
    (
        "camellia",
        &[UiAction::ApplyPreset("female_camellia")],
        &[(WorkspaceLayerTab::L3Appearance, 3, 5)],
    ),
    (
        "street",
        &[UiAction::Meet(Outfit::Street)],
        &[(WorkspaceLayerTab::L3Appearance, HAIR_PAGE, CLOSET_PAGE + 1)],
    ),
];

fn studio() -> StudioApp {
    let window = WindowHint {
        x: None,
        y: None,
        width: 1024,
        height: 640,
    };
    let bundle = StudioOverrideBundle::default();
    let mut app = StudioApp::new(bundle, false, false, Some(1), None, window);
    app.apply_action(UiAction::Navigate(AppScreen::Workspace), 0.0);
    app
}

/// The sliders of the editor panel as it is now.
fn sliders(app: &StudioApp) -> Vec<UiAction> {
    let snap = app.ui_snapshot(0.0);
    let frame = build_diegetic_ui(&snap, Vec3::Z * 3.0, Vec3::ZERO, 1.6, &app.fonts, 0);
    let hits = frame.panels[0].hits.iter();
    hits.filter(|h| h.is_slider).map(|h| h.action).collect()
}

/// Settings that are seen without another look at the shape: the paint, what
/// the skin is shaded with, and the stage.
fn manner(app: &StudioApp) -> (Option<u32>, String) {
    let p = &app.deform;
    let paint = p.needs_atlas().then(|| Atlas::key(p));
    let rest = format!(
        "{:?} {:?} {:?} {:?} {:?}",
        p.face_detail,
        p.skin_smoothness,
        p.portrait.motion,
        app.soft_cfg,
        [
            app.divider,
            app.peeler,
            app.outline_px,
            app.light_azimuth_deg
        ],
    );
    (paint, rest)
}

fn shape(app: &StudioApp) -> EvaluatedSculptedCharacter {
    deform_sculpted_character(&app.active_asset(), &app.deform, MeshDetailLevel::Draft)
}

/// Whether the difference could be noticed on stage.
fn differ(a: &EvaluatedSculptedCharacter, b: &EvaluatedSculptedCharacter) -> bool {
    a.submeshes.len() != b.submeshes.len()
        || a.submeshes.iter().zip(&b.submeshes).any(|(a, b)| {
            a.vertices.len() != b.vertices.len()
                || a.vertices
                    .iter()
                    .zip(&b.vertices)
                    .any(|(v, w)| v.pos.distance(w.pos) > 0.0005 || v.uv.distance(w.uv) > 0.005)
        })
}

/// Sliders of one character that change nothing.
fn idle_sliders(app: &mut StudioApp, (who, way, pages): Role) -> Vec<String> {
    for &action in way {
        app.apply_action(action, 0.0);
    }
    let before = app.deform.clone();
    let as_it_was = shape(app);
    let mut seen = HashSet::new();
    let mut idle = Vec::new();
    for &(tab, first, end) in pages {
        app.apply_action(UiAction::SelectWorkspaceTab(tab), 0.0);
        for page in first..end {
            app.apply_action(UiAction::SelectSubTab(page), 0.0);
            for slider in sliders(app) {
                // The same slider on another page needs no second look.
                if !seen.insert(format!("{slider:?}")) {
                    continue;
                }
                app.apply_action(slider, 0.0);
                let (low, kept) = (manner(app), app.deform.clone());
                // The far end of a hue is its beginning again.
                app.apply_action(slider, 0.7);
                let changed = manner(app) != low || {
                    let high = shape(app);
                    // A touch puts on the clothes or the hair it belongs to.
                    // Only without that is the character itself the other end.
                    let p = &app.deform;
                    let same = p.outfit_style == before.outfit_style
                        && p.hair_style == before.hair_style
                        && differ(&as_it_was, &high);
                    same || {
                        app.deform = kept;
                        differ(&shape(app), &high)
                    }
                };
                if !changed {
                    idle.push(format!("{who}: {slider:?} on page {page} of {tab:?}"));
                }
                app.deform = before.clone();
            }
        }
    }
    assert!(!seen.is_empty(), "{who} has no sliders");
    idle
}

#[test]
fn every_offered_slider_changes_the_character() {
    let mut app = studio();
    let all = CAST
        .into_iter()
        .flat_map(|role| idle_sliders(&mut app, role));
    let idle: Vec<String> = all.collect();
    assert!(idle.is_empty(), "nothing happens:\n{}", idle.join("\n"));
}
