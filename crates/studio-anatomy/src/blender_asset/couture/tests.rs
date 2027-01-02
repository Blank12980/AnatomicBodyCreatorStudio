//! The complete illustrated character: every garment, lock and drawn eye.
use super::super::atelier::{Garment, HAIR_TIES};
use super::super::{
    deform_sculpted_character, BoneRole, EvaluatedSculptedCharacter, EvaluatedSculptedSubmesh,
    EvaluatedVertex, FaceAnatomyParams, LimbState, MeshDetailLevel, SculptedCharacterAsset,
    SculptedSubmesh, SubmeshLayer,
};
use super::{visage, Atlas, CausalDeformParams, Design, Pattern, Scheme, Vec2, Vec3};
use std::path::Path;
use std::sync::OnceLock;

const CLOTH: u8 = 20;
const HAIR: u8 = 21;
const EYES: u8 = 22;
const INK: u8 = 23;

/// Both mannequins are loaded once for all tests.
pub(in crate::blender_asset) fn asset(sex: &str) -> &'static SculptedCharacterAsset {
    static LOADED: [OnceLock<SculptedCharacterAsset>; 2] = [const { OnceLock::new() }; 2];
    LOADED[usize::from(sex == "male")].get_or_init(|| {
        let files = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters");
        SculptedCharacterAsset::load_from_path(&files.join(format!("{sex}_canon.abcs"))).unwrap()
    })
}

fn draft(asset: &SculptedCharacterAsset, p: &CausalDeformParams) -> EvaluatedSculptedCharacter {
    deform_sculpted_character(asset, p, MeshDetailLevel::Draft)
}

fn parts(ch: &EvaluatedSculptedCharacter) -> Vec<u32> {
    let worn = |sm: &&EvaluatedSculptedSubmesh| sm.material_id == CLOTH;
    let mut ids: Vec<_> = ch
        .submeshes
        .iter()
        .filter(worn)
        .map(|sm| sm.vertices[0].part_id)
        .filter(|id| *id >= 200)
        .collect();
    ids.sort_unstable();
    ids
}

fn part(ch: &EvaluatedSculptedCharacter, id: u32) -> &EvaluatedSculptedSubmesh {
    ch.submeshes
        .iter()
        .find(|sm| sm.material_id == CLOTH && sm.vertices[0].part_id == id)
        .unwrap()
}

fn painted(ch: &EvaluatedSculptedCharacter, material: u8) -> &EvaluatedSculptedSubmesh {
    ch.submeshes
        .iter()
        .find(|sm| sm.material_id == material)
        .unwrap()
}

fn center(sm: &EvaluatedSculptedSubmesh) -> Vec3 {
    sm.vertices.iter().map(|v| v.pos).sum::<Vec3>() / sm.vertices.len() as f32
}

#[test]
fn complete_looks_stay_sound_and_keep_their_topology_in_motion() {
    let asset = asset("female");
    for scheme in Scheme::ALL {
        let mut p = CausalDeformParams::illustrated(scheme);
        let still = draft(asset, &p);
        assert_eq!(parts(&still), (200..=HAIR_TIES).collect::<Vec<_>>());
        for material in [HAIR, EYES, INK] {
            assert!(!painted(&still, material).indices.is_empty());
        }
        // The sculpted eyes and the other hairstyles give way to the drawing.
        let hidden = |sm: &EvaluatedSculptedSubmesh| {
            matches!(sm.layer, SubmeshLayer::L3Eyes) && sm.material_id < CLOTH
                || matches!(
                    sm.layer,
                    SubmeshLayer::L3HairShort | SubmeshLayer::L3HairBob | SubmeshLayer::L3HairLong
                )
        };
        assert!(!still.submeshes.iter().any(hidden));

        p.action.shoulder = [38.0, -26.0];
        p.action.elbow = [70.0, 24.0];
        p.head_yaw_deg = 20.0;
        p.spine_arch_deg = 9.0;
        p.blink_weight = 1.0;
        p.wardrobe.hem = 0.8;
        p.wardrobe.tails = -0.7;
        p.wardrobe.flare = 1.0;
        let moved = draft(asset, &p);
        assert_eq!(still.submeshes.len(), moved.submeshes.len());
        for (a, b) in still.submeshes.iter().zip(&moved.submeshes) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.indices, b.indices, "{}", a.name);
            assert_eq!(a.vertices.len(), b.vertices.len(), "{}", a.name);
            if b.material_id < CLOTH {
                continue;
            }
            for v in &b.vertices {
                assert!(v.pos.is_finite() && v.pos.length() < 3.0, "{}", b.name);
                assert!((v.normal.length() - 1.0).abs() < 1e-2, "{}", b.name);
                if b.material_id != INK {
                    assert!(v.uv.min_element() >= 0.0 && v.uv.max_element() <= 1.0);
                }
            }
        }
    }
}

#[test]
fn garments_follow_the_limbs_they_are_worn_on() {
    let asset = asset("female");
    let mut p = CausalDeformParams::illustrated(Scheme::Lotus);
    let rest = draft(asset, &p);
    p.action.shoulder = [48.0, 0.0];
    let raised = draft(asset, &p);
    let shift = |id| {
        let [a, b] = [&rest, &raised].map(|ch| center(part(ch, id)));
        a.distance(b)
    };
    assert!(shift(203) > 0.08, "left sleeve moved {}", shift(203));
    assert!(shift(205) < 0.01, "right sleeve moved {}", shift(205));
    assert!(shift(204) < 0.005 && shift(206) < 0.005);

    p.limb_presence = [
        LimbState::Stump,
        LimbState::Full,
        LimbState::Full,
        LimbState::Stump,
    ];
    let left = parts(&draft(asset, &p));
    assert_eq!(left, [200, 201, 202, 204, 205, HAIR_TIES]);
}

#[test]
fn painted_costume_splits_into_pieces_and_comes_back() {
    let asset = asset("female");
    let whole = CausalDeformParams::illustrated(Scheme::Iris);
    let mut p = whole.clone();
    p.toggle_piece(Garment::Hat);
    assert!(p.painted_cut() && !p.wears(Garment::Hat) && p.wears(Garment::Jacket));
    let ids = parts(&draft(asset, &p));
    assert_eq!(ids, [200, 201, 203, 204, 205, 206, HAIR_TIES]);
    p.toggle_piece(Garment::Hat);
    assert_eq!(p, whole);

    // The same pieces can be worn in either cut.
    p.toggle_piece(Garment::Skirt);
    p.toggle_cut();
    assert!(!p.painted_cut() && !p.wears(Garment::Skirt) && p.wears(Garment::Hat));
    assert_eq!(p.outfit_style, CausalDeformParams::BLACK_UNDERWEAR);
    p.toggle_piece(Garment::Skirt);
    assert_eq!(p.outfit_style, CausalDeformParams::ASTRA);
    p.toggle_cut();
    assert_eq!(p, whole);

    p.toggle_piece(Garment::Hat);
    p.choose_outfit(2);
    assert_eq!((p.outfit_style, p.wardrobe.pieces), (2, [false; 7]));
    assert!(!p.painted_cut());
    p.choose_outfit(CausalDeformParams::ASTRA);
    assert!(!p.wardrobe.painted);
    p.choose_outfit(CausalDeformParams::COUTURE);
    assert_eq!(p, whole);
}

#[test]
fn drawn_eyes_close_and_the_brows_carry_the_expression() {
    let asset = asset("female");
    let mut p = CausalDeformParams::illustrated(Scheme::Maple);
    let open = draft(asset, &p);
    p.blink_weight = 1.0;
    let shut = draft(asset, &p);
    // Tallest opening across the eye. The closed lids meet along a curve.
    let opening = |ch| {
        let mut columns = std::collections::HashMap::new();
        for v in &painted(ch, EYES).vertices {
            let span = columns
                .entry((v.pos.x * 700.0).floor() as i32)
                .or_insert((f32::MAX, f32::MIN));
            *span = (span.0.min(v.pos.y), span.1.max(v.pos.y));
        }
        let heights = columns.values().map(|(lo, hi)| hi - lo);
        heights.fold(0.0, f32::max)
    };
    assert!(opening(&open) > 0.028, "open eye {}", opening(&open));
    assert!(opening(&shut) < 0.004, "shut eye {}", opening(&shut));
    assert!(center(painted(&open, INK)).y > center(painted(&shut, INK)).y + 0.002);

    p.blink_weight = 0.0;
    p.expression_preset = studio_schema::FacialExpressionPreset::Angry;
    p.expression_intensity = 1.0;
    let angry = draft(asset, &p);
    let moved = painted(&open, INK)
        .vertices
        .iter()
        .zip(&painted(&angry, INK).vertices)
        .map(|(a, b)| a.pos.distance(b.pos))
        .fold(0.0, f32::max);
    assert!(moved > 0.002, "brows moved {moved}");
}

#[test]
fn drawing_choices_change_the_look_but_not_the_shape() {
    let asset = asset("female");
    let base = CausalDeformParams::illustrated(Scheme::Peony);
    let first = draft(asset, &base);
    let edits: [fn(&mut Design); 4] = [
        |d| d.cloth = Scheme::Maple,
        |d| d.hair = Scheme::Lotus,
        |d| d.pattern = Pattern::Cloud,
        |d| d.tips = 0.1,
    ];
    for edit in edits {
        let mut p = base.clone();
        edit(&mut p.design);
        let next = draft(asset, &p);
        assert_eq!(first.causal_hashes.l1, next.causal_hashes.l1);
        assert_eq!(first.causal_hashes.l2, next.causal_hashes.l2);
        assert_ne!(first.causal_hashes.l3, next.causal_hashes.l3);
        assert_ne!(Atlas::key(&base), Atlas::key(&p));
        assert_eq!(first.total_tris, next.total_tris);
        let same = |id| {
            let [a, b] = [&first, &next].map(|ch| center(part(ch, id)));
            a.distance(b) < 1e-6
        };
        assert!((200..=HAIR_TIES).all(same));
    }
    let mut posed = base.clone();
    posed.action.elbow = [40.0; 2];
    posed.head_yaw_deg = 12.0;
    assert_eq!(Atlas::key(&base), Atlas::key(&posed));
}

#[test]
fn models_have_the_drawing_that_suits_their_head_and_can_do_without_it() {
    let [mira, astra] = [CausalDeformParams::mira(), CausalDeformParams::astra()];
    // Two of them keep the face they have, the third one has a round one.
    for (p, round) in [
        (mira, false),
        (astra, false),
        (CausalDeformParams::camellia(), true),
    ] {
        assert_eq!((p.design.drawn, p.design.adult), (round, !round));
        let mut other = p.clone();
        other.toggle_drawing(true);
        assert!(!other.design.is_drawn());
        assert_eq!(other.design, Design::default());
        // Nothing but the face and the hair is painted.
        assert!(!p.painted_cut() && other.needs_atlas());
        other.hair_style = 0;
        assert!(!other.needs_atlas());
        other.hair_style = p.hair_style;
        other.toggle_drawing(true);
        assert_eq!(other, p);
        // The round face is cut for the female head.
        other.toggle_drawing(false);
        other.toggle_drawing(false);
        assert!(other.design.adult && !other.design.drawn);
    }
    assert!(!CausalDeformParams::default().design.is_drawn());
}

#[test]
fn the_male_model_leaves_the_costume_and_wears_sculpted_locks() {
    // The costume is cut for the female model. The male one keeps sportswear.
    let asset = asset("male");
    let mut p = CausalDeformParams {
        outfit_style: CausalDeformParams::COUTURE,
        hair_style: CausalDeformParams::SCULPTED_HAIR,
        ..CausalDeformParams::default()
    };
    p.wardrobe.painted = true;
    let ch = draft(asset, &p);
    assert_eq!(parts(&ch), [HAIR_TIES]);
    assert!(ch.submeshes.iter().any(|sm| sm.name == "Fitted base"));
    assert!(!painted(&ch, HAIR).indices.is_empty());
}

/// Skin of the head in millimetres around the point between the eyes.
fn face(asset: &SculptedCharacterAsset, ch: &EvaluatedSculptedCharacter) -> Vec<Vec3> {
    let head = asset.bones.iter().position(|b| b.role == BoneRole::Head);
    let inverse = ch.pose.mats[head.unwrap()].inverse();
    let origin = Vec3::new(0.0, asset.face_landmarks.eye_l.y, 0.0);
    let skin = ch.submeshes.iter().find(|sm| sm.name == skin_name(asset));
    let local = |v: &EvaluatedVertex| (inverse.transform_point3(v.pos) - origin) * 1000.0;
    skin.unwrap().vertices.iter().map(local).collect()
}

pub(super) fn skin_name(asset: &SculptedCharacterAsset) -> &str {
    let is_skin = |s: &&SculptedSubmesh| s.material_id == 7 && !s.quads.is_empty();
    &asset.submeshes.iter().find(is_skin).unwrap().name
}

#[test]
fn drawn_face_is_a_sound_sculpture_with_a_soft_profile() {
    let asset = asset("female");
    let ch = draft(asset, &CausalDeformParams::illustrated(Scheme::Peony));
    let skin = face(asset, &ch);
    assert!(skin.iter().all(|p| p.is_finite()));

    // The profile runs along the middle: nose, lips behind it, then the chin.
    let foremost = |y: f32, reach: f32| {
        let near = skin
            .iter()
            .filter(|p| p.x.abs() < 6.0 && (p.y - y).abs() < reach && p.z > 40.0);
        near.map(|p| p.z).fold(f32::MIN, f32::max)
    };
    let [bridge, nose, lips, chin] =
        [(-3.0, 4.0), (-33.0, 3.0), (-57.0, 5.0), (-75.0, 4.0)].map(|(y, r)| foremost(y, r));
    assert!(nose > bridge + 9.0 && nose > lips + 8.0, "{nose} {lips}");
    assert!(lips > chin && chin > lips - 7.0, "{lips} {chin}");
    // Lips stay behind the line from the nose tip to the chin.
    assert!(lips < nose + (chin - nose) * (57.0 - 33.0) / (75.0 - 33.0) + 1.0);

    // Cheeks are wide under the eyes and narrow down to the chin.
    let width = |y: f32| {
        let level = skin.iter().filter(|p| (p.y - y).abs() < 4.0 && p.z > 30.0);
        level.map(|p| p.x.abs()).fold(0.0, f32::max)
    };
    let [cheek, jaw, tip] = [-20.0, -58.0, -80.0].map(width);
    assert!(cheek > jaw + 8.0 && jaw > tip + 12.0, "{cheek} {jaw} {tip}");

    // Both halves are the same. The lining of the mouth lies deeper.
    for p in skin
        .iter()
        .filter(|p| p.x > 2.0 && p.z > 56.0 && p.y > -90.0)
    {
        let mirror = Vec3::new(-p.x, p.y, p.z);
        let gap = skin
            .iter()
            .map(|q| q.distance(mirror))
            .fold(f32::MAX, f32::min);
        assert!(gap < 0.6, "{p} misses its mirror by {gap}");
    }
}

#[test]
fn drawn_face_still_answers_to_sliders_and_expressions() {
    let asset = asset("female");
    let calm = CausalDeformParams::illustrated(Scheme::Iris);
    let rest = face(asset, &draft(asset, &calm));
    let moved = |edit: fn(&mut CausalDeformParams), lo: Vec3, hi: Vec3| {
        let mut p = calm.clone();
        edit(&mut p);
        let next = face(asset, &draft(asset, &p));
        let inside = |p: &Vec3| p.cmpge(lo).all() && p.cmple(hi).all();
        let pairs = rest.iter().zip(&next).filter(|(a, _)| inside(a));
        pairs.map(|(a, b)| a.distance(*b)).fold(0.0, f32::max)
    };
    let nose = (Vec3::new(-8.0, -40.0, 70.0), Vec3::new(8.0, -26.0, 130.0));
    let mouth = (Vec3::new(-26.0, -66.0, 60.0), Vec3::new(26.0, -48.0, 120.0));
    let chin = (Vec3::new(-14.0, -92.0, 40.0), Vec3::new(14.0, -76.0, 120.0));
    let longer = moved(|p| p.face.nose_length += 0.6, nose.0, nose.1);
    assert!(longer > 0.8, "nose {longer}");
    let open = moved(|p| p.jaw_open = 0.8, chin.0, chin.1);
    assert!(open > 4.0, "jaw {open}");
    let happy = |p: &mut CausalDeformParams| {
        p.expression_preset = studio_schema::FacialExpressionPreset::Happy;
        p.expression_intensity = 1.0;
    };
    let smile = moved(happy, mouth.0, mouth.1);
    assert!(smile > 1.5, "smile {smile}");
}

/// Vertices of a part in the frame of the head, millimetres from the point
/// between the eyes.
fn on_head(
    asset: &SculptedCharacterAsset,
    ch: &EvaluatedSculptedCharacter,
    sm: &EvaluatedSculptedSubmesh,
) -> Vec<Vec3> {
    let head = asset.bones.iter().position(|b| b.role == BoneRole::Head);
    let inverse = ch.pose.mats[head.unwrap()].inverse();
    let origin = Vec3::new(0.0, asset.face_landmarks.eye_l.y, 0.0);
    let local = |v: &EvaluatedVertex| (inverse.transform_point3(v.pos) - origin) * 1000.0;
    sm.vertices.iter().map(local).collect()
}

/// Where the line through `at` pierces a triangle seen along the third axis.
fn pierce([a, b, c]: [Vec3; 3], at: Vec2) -> Option<f32> {
    let [u, v, w] = [
        b.truncate() - a.truncate(),
        c.truncate() - a.truncate(),
        at - a.truncate(),
    ];
    let area = u.perp_dot(v);
    let (s, t) = (w.perp_dot(v) / area, u.perp_dot(w) / area);
    (s >= 0.0 && t >= 0.0 && s + t <= 1.0).then_some(a.z + (b.z - a.z) * s + (c.z - a.z) * t)
}

/// A head with modelled sockets and nostrils under a drawing. Seen from the
/// front nothing of them may show around it, wherever the sliders are.
#[test]
fn a_drawing_leaves_no_pit_and_no_fold_around_eyes_and_nose() {
    let adult = |edit: fn(&mut FaceAnatomyParams)| {
        let mut p = CausalDeformParams::default();
        p.design.adult = true;
        edit(&mut p.face);
        p
    };
    let wide = |f: &mut FaceAnatomyParams| {
        (f.eye_size, f.eye_openness, f.eye_slant) = (0.6, 0.6, 0.8);
        (f.eyelid_hood, f.nostril_flare, f.nose_width) = (-0.5, 0.6, 0.5);
    };
    let narrow = |f: &mut FaceAnatomyParams| {
        (f.eye_size, f.eye_openness, f.eye_slant) = (-0.5, -0.6, -0.8);
        (f.eyelid_hood, f.nostril_flare, f.nose_width) = (1.0, -0.5, -0.5);
    };
    for (sex, p) in [
        ("female", adult(|_| {})),
        ("female", adult(wide)),
        ("female", adult(narrow)),
        ("male", adult(|_| {})),
        ("male", adult(wide)),
        ("male", adult(narrow)),
        ("female", CausalDeformParams::mira()),
        ("female", CausalDeformParams::illustrated(Scheme::Peony)),
    ] {
        let asset = asset(sex);
        let ch = draft(asset, &p);
        let named = |name: &str| ch.submeshes.iter().find(|s| s.name == name).unwrap();
        let (skin, sheet) = (named(skin_name(asset)), named("Drawn | Eyelids:7"));
        let at = on_head(asset, &ch, skin);
        let mask = visage::Mask::of(&p, asset.gender);
        let eye = mask.eye();
        let edge: Vec<Vec2> = on_head(asset, &ch, sheet)
            .iter()
            .filter(|p| p.x > 0.0)
            .map(|p| p.truncate() - eye)
            .collect();
        let corners = |t: &[u32]| [0, 1, 2].map(|k| at[t[k] as usize]);

        for step in 0..36 {
            let way = Vec2::from_angle(step as f32 * std::f32::consts::TAU / 36.0);
            let reach = edge.iter().map(|q| q.dot(way)).fold(0.0, f32::max);
            for past in [0.5, 1.0, 2.0, 3.0, 4.5, 6.0] {
                let q = eye + way * (reach + past);
                let skin = skin.indices.chunks_exact(3);
                let top = skin.filter_map(|t| pierce(corners(t), q));
                let depth = top.fold(f32::MIN, f32::max) - mask.surface(q);
                assert!(depth.abs() < 2.5, "{sex} {:?}: {depth} at {q}", p.face);
            }
        }

        // A triangle that is turned over would take the ink of an outline.
        // What is left of the sockets lies deep under the skin.
        let wing = mask.unpaint(Vec2::new(9.8, -35.4));
        for t in skin.indices.chunks_exact(3) {
            let [a, b, c] = corners(t);
            let middle = (a + b + c) / 3.0;
            let q = Vec2::new(middle.x.abs(), middle.y);
            let by_eye = ((q - eye) / Vec2::new(25.0, 18.0)).length() < 1.0
                && !edge.iter().any(|e| e.distance(q - eye) < 2.5);
            let by_nose = ((q - wing) / Vec2::new(8.0, 9.0)).length() < 1.0;
            let over = (b - a).cross(c - a).z < 0.0;
            if over && middle.z > 50.0 && (by_eye || by_nose) {
                let skin = skin.indices.chunks_exact(3);
                let above = skin.filter_map(|t| pierce(corners(t), middle.truncate()));
                let above = above.fold(f32::MIN, f32::max) - middle.z;
                assert!(above > 2.0, "{sex} {:?}: a fold at {middle}", p.face);
            }
        }
    }
}

/// A doll can keep a part of the modelled head. Its large eyes used to sink
/// into the temples there.
#[test]
fn drawn_eyes_lie_on_a_head_that_is_only_partly_drawn() {
    let asset = asset("female");
    for (compact, profile) in [
        (1.0, 1.0),
        (0.5, 0.5),
        (0.0, 0.0),
        (0.0, 1.0),
        (1.0, 0.0),
        (0.2, 0.7),
    ] {
        let mut p = CausalDeformParams::illustrated(Scheme::Peony);
        (p.portrait.compact, p.portrait.profile) = (compact, profile);
        let ch = draft(asset, &p);
        let named = |name: &str| ch.submeshes.iter().find(|s| s.name.contains(name));
        let skin = named(skin_name(asset)).unwrap();
        let at = on_head(asset, &ch, skin);
        let corners = |t: &[u32]| [0, 1, 2].map(|k| at[t[k] as usize]);
        for name in ["Drawn | Eyelids:7", "Lashes and brows"] {
            let sheet = on_head(asset, &ch, named(name).unwrap());
            for q in sheet.iter().filter(|q| q.x > 0.0) {
                let skin = skin.indices.chunks_exact(3);
                let top = skin.filter_map(|t| pierce(corners(t), q.truncate()));
                let over = q.z - top.fold(f32::MIN, f32::max);
                assert!(over > 0.0, "{compact} {profile}, {name}: {over} at {q}");
            }
        }
    }
}

/// The brows used to sink in as soon as the eyes moved over the curved face.
#[test]
fn brows_lie_on_the_skin_wherever_the_sliders_are() {
    type Edit = fn(&mut FaceAnatomyParams, f32);
    let sliders: [Edit; 5] = [
        |f, v| f.eye_spacing = v,
        |f, v| f.eye_height = v,
        |f, v| f.eye_depth = v,
        |f, v| f.brow_ridge = v,
        |f, v| f.forehead_height = v,
    ];
    let mut adult = CausalDeformParams::default();
    adult.design.adult = true;
    for (sex, p) in [
        ("female", adult.clone()),
        ("male", adult),
        ("female", CausalDeformParams::illustrated(Scheme::Peony)),
    ] {
        let asset = asset(sex);
        for (k, edit) in sliders.iter().enumerate() {
            for end in [-1.0, 1.0] {
                let mut p = p.clone();
                edit(&mut p.face, end);
                let ch = draft(asset, &p);
                let skin = ch.submeshes.iter().find(|s| s.name == skin_name(asset));
                let skin = skin.unwrap();
                let at = on_head(asset, &ch, skin);
                let eye = visage::Mask::of(&p, asset.gender).eye().y + 5.5 * p.face.eye_height;
                let ink = on_head(asset, &ch, painted(&ch, INK));
                let brow: Vec<_> = ink
                    .iter()
                    .filter(|q| q.x > 0.0 && q.y > eye + 15.0)
                    .collect();
                assert!(brow.len() > 40);
                for q in brow {
                    let skin = skin.indices.chunks_exact(3);
                    let corners = |t: &[u32]| [0, 1, 2].map(|k| at[t[k] as usize]);
                    let top = skin.filter_map(|t| pierce(corners(t), q.truncate()));
                    let over = q.z - top.fold(f32::MIN, f32::max);
                    assert!(
                        (0.3..4.0).contains(&over),
                        "{sex}, slider {k} at {end}: {over} at {q}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_fringe_leaves_the_eyes_free_and_the_hat_covers_the_crown() {
    let asset = asset("female");
    let ch = draft(asset, &CausalDeformParams::illustrated(Scheme::Peony));
    let hair = painted(&ch, HAIR);
    let locks = on_head(asset, &ch, hair);
    let eyes = on_head(asset, &ch, painted(&ch, EYES));

    // Seen from the front no lock lies over a pupil or the iris around it.
    for side in [-1.0, 1.0] {
        let eye: Vec<_> = eyes.iter().filter(|p| p.x * side > 0.0).collect();
        let middle = eye.iter().copied().sum::<Vec3>() / eye.len() as f32;
        for (dx, dy) in [(0.0, 0.0), (7.0, 0.0), (-7.0, 0.0), (0.0, 9.0), (0.0, -9.0)] {
            let at = middle.truncate() + Vec2::new(dx, dy);
            let covers = |t: &[u32]| {
                let corners = [0, 1, 2].map(|k| locks[t[k] as usize]);
                pierce(corners, at).is_some_and(|z| z > middle.z)
            };
            assert!(!hair.indices.chunks_exact(3).any(covers), "lock at {at}");
        }
    }

    // Above the hair of the crown there is always a piece of the hat.
    let hat = part(&ch, Garment::Hat.id());
    let top = |p: Vec3| Vec3::new(p.x, p.z, p.y);
    let cover: Vec<_> = on_head(asset, &ch, hat).into_iter().map(top).collect();
    let crown = locks.iter().filter(|p| p.y > 92.0).step_by(23);
    let mut seen = 0;
    for p in crown {
        let under = |t: &[u32]| {
            let corners = [0, 1, 2].map(|k| cover[t[k] as usize]);
            pierce(corners, Vec2::new(p.x, p.z)).is_some_and(|y| y > p.y)
        };
        assert!(hat.indices.chunks_exact(3).any(under), "hair at {p}");
        seen += 1;
    }
    assert!(seen > 100, "{seen} points of the crown");
}

#[test]
fn the_collar_opens_below_the_chin_and_the_ribbons_belong_to_the_hat() {
    let asset = asset("female");
    let mut p = CausalDeformParams::illustrated(Scheme::Peony);
    let ch = draft(asset, &p);
    let coat = on_head(asset, &ch, part(&ch, Garment::Jacket.id()));
    let rim = |x: f32| {
        let front = coat
            .iter()
            .filter(|p| p.z > 0.0 && (p.x.abs() - x).abs() < 3.0);
        front.map(|p| p.y).fold(f32::MIN, f32::max)
    };
    let chin = face(asset, &ch)
        .iter()
        .filter(|p| p.x.abs() < 6.0 && p.z > 70.0 && p.y > -100.0)
        .map(|p| p.y)
        .fold(f32::MAX, f32::min);
    assert!(rim(0.0) < chin - 20.0, "{} {chin}", rim(0.0));
    assert!(rim(36.0) > rim(0.0) + 20.0, "{} {}", rim(36.0), rim(0.0));

    // Without the hat the ties carry the long ribbons themselves.
    let long = |ch: &EvaluatedSculptedCharacter, id| part(ch, id).indices.len();
    let worn = long(&ch, HAIR_TIES);
    p.toggle_piece(Garment::Hat);
    let bare = draft(asset, &p);
    assert!(long(&bare, HAIR_TIES) > worn);
}

#[test]
fn the_lip_line_rides_on_the_drawn_lips() {
    let asset = asset("female");
    for jaw in [0.0, 0.6, 1.0] {
        let mut p = CausalDeformParams::illustrated(Scheme::Peony);
        p.jaw_open = jaw;
        let ch = draft(asset, &p);
        let skin = ch.submeshes.iter().find(|sm| sm.name == skin_name(asset));
        let skin = &skin.unwrap().vertices;
        // The line is the last thing drawn, a band in one colour.
        let mouth = ch.submeshes.iter().find(|sm| sm.name.contains("Mouth"));
        let mouth = &mouth.unwrap().vertices;
        let ink = mouth.last().unwrap().color;
        let line = mouth.rsplit(|v| v.color != ink).next().unwrap();
        assert!(line.len() > 30);
        for v in line {
            let gaps = skin.iter().map(|s| s.pos.distance(v.pos));
            let gap = gaps.fold(f32::MAX, f32::min);
            assert!(gap < 0.0026, "jaw {jaw}: lip line {gap} off the skin");
        }
    }
}

#[test]
fn a_face_coordinate_leads_back_to_its_place() {
    let anchors = asset("female").face_uv_anchors;
    for p in [(0.0, -33.0), (38.5, -4.0), (-12.0, -57.0), (30.0, 40.0)] {
        let p = Vec2::from(p);
        let uv = visage::skin_uv(&anchors, p);
        assert!(visage::skin_point(&anchors, uv).distance(p) < 1e-2);
    }
}

#[test]
fn a_gesture_takes_the_hand_and_its_sleeve_to_the_place() {
    use super::super::Reach;
    let asset = asset("female");
    let rest = CausalDeformParams::illustrated(Scheme::Peony);
    let role = |r| asset.bones.iter().position(|b| b.role == r).unwrap();
    let joint = |ch: &EvaluatedSculptedCharacter, r| {
        let i = role(r);
        ch.pose.mats[i].transform_point3(asset.bones[i].head_rest)
    };
    let base = draft(asset, &rest);
    let [shoulder, elbow, wrist] =
        [BoneRole::UpperArmR, BoneRole::LowerArmR, BoneRole::HandR].map(|r| joint(&base, r));
    let length = shoulder.distance(elbow) + elbow.distance(wrist);

    let mut p = rest.clone();
    p.reach[1] = Reach {
        weight: 1.0,
        wrist: Vec3::new(0.36, 0.24, 0.34),
        elbow: Vec3::new(0.4, -0.9, 0.1),
        turn_deg: 40.0,
        bend_deg: -8.0,
    };
    let raised = draft(asset, &p);
    let hand = joint(&raised, BoneRole::HandR);
    let want = shoulder + Vec3::new(-0.36, 0.24, 0.34) * length;
    assert!(hand.distance(want) < 0.004, "{hand} {want}");
    assert!(joint(&raised, BoneRole::LowerArmR).y < hand.y - 0.1);
    // Left arm, legs and topology keep still, the sleeve comes along.
    for r in [BoneRole::HandL, BoneRole::FootR, BoneRole::Head] {
        assert!(joint(&raised, r).distance(joint(&base, r)) < 1e-5);
    }
    assert_eq!(raised.total_tris, base.total_tris);
    let sleeve = part(&raised, Garment::SleeveRight.id());
    let near = sleeve.vertices.iter().map(|v| v.pos.distance(hand));
    assert!(near.fold(f32::MAX, f32::min) < 0.10);
    for sm in &raised.submeshes {
        assert!(sm
            .vertices
            .iter()
            .all(|v| v.pos.is_finite() && v.normal.is_finite()));
    }

    // Half of a gesture lies between, none of it changes nothing.
    p.reach[1].weight = 0.5;
    let half = joint(&draft(asset, &p), BoneRole::HandR);
    assert!(half.y > wrist.y + 0.05 && half.y < hand.y - 0.05);
    p.reach[1].weight = 0.0;
    let none = draft(asset, &p);
    assert_eq!(joint(&none, BoneRole::HandR), joint(&base, BoneRole::HandR));
}
