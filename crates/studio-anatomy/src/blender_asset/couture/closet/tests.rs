//! The catalogue on both mannequins: every combination fits, moves with the
//! body and stays outside of it.
use super::super::super::{
    deform_sculpted_character, EvaluatedSculptedCharacter, EvaluatedSculptedSubmesh,
    EvaluatedVertex, LimbState, MeshDetailLevel, SculptedCharacterAsset, SubmeshLayer,
};
use super::super::tests::asset;
use super::super::{Atlas, Dab, Scheme};
use super::paint::Hue;
use super::*;

const CLOTH: u8 = 20;

fn draft(asset: &SculptedCharacterAsset, p: &CausalDeformParams) -> EvaluatedSculptedCharacter {
    deform_sculpted_character(asset, p, MeshDetailLevel::Draft)
}

fn dressed(kind: Outfit) -> CausalDeformParams {
    let mut p = CausalDeformParams {
        hair_style: 0,
        ..Default::default()
    };
    p.choose_closet(kind);
    p
}

fn worn(ch: &EvaluatedSculptedCharacter) -> impl Iterator<Item = &EvaluatedSculptedSubmesh> {
    ch.submeshes.iter().filter(|sm| {
        let id = sm.vertices.first().map_or(0, |v| v.part_id);
        (Part::Top as u32..=Part::Base as u32).contains(&id)
    })
}

fn ids(ch: &EvaluatedSculptedCharacter) -> Vec<u32> {
    let mut ids: Vec<_> = worn(ch).map(|sm| sm.vertices[0].part_id).collect();
    ids.sort_unstable();
    ids
}

fn skin(ch: &EvaluatedSculptedCharacter) -> &EvaluatedSculptedSubmesh {
    let is_skin =
        |sm: &&EvaluatedSculptedSubmesh| sm.layer == SubmeshLayer::L3Body && sm.material_id == 7;
    ch.submeshes.iter().find(is_skin).unwrap()
}

fn assert_sound(ch: &EvaluatedSculptedCharacter, who: &str) {
    for sm in worn(ch) {
        assert_eq!(sm.material_id, CLOTH, "{who} {}", sm.name);
        assert!(sm.indices.len() >= 60 && sm.indices.len() % 3 == 0);
        let count = sm.vertices.len() as u32;
        assert!(sm.indices.iter().all(|&i| i < count), "{who} {}", sm.name);
        for v in &sm.vertices {
            assert!(
                v.pos.is_finite() && v.pos.length() < 3.0,
                "{who} {}",
                sm.name
            );
            let n = v.normal.length();
            assert!((n - 1.0).abs() < 1e-2, "{who} {} {n}", sm.name);
            let painted = v.uv.min_element() >= 0.0 && v.uv.max_element() <= 1.0;
            assert!(painted, "{who} {} {}", sm.name, v.uv);
        }
    }
}

/// Nothing below comes through. The numbers are millimetres.
fn assert_clean(
    asset: &SculptedCharacterAsset,
    p: &CausalDeformParams,
    ch: &EvaluatedSculptedCharacter,
    who: &str,
) {
    let [skin, cloth] = ch.cloth_clashes(asset, &p.closet);
    assert!(skin.deep < 0.002, "{who}: skin {skin:?}");
    assert!(cloth.deep < 0.006, "{who}: cloth {cloth:?}");
}

#[test]
fn outfits_are_sound_and_keep_their_topology_in_motion() {
    for sex in ["female", "male"] {
        let asset = asset(sex);
        for &kind in Outfit::ALL {
            let who = format!("{sex} {kind:?}");
            let mut p = dressed(kind);
            let still = draft(asset, &p);
            assert_sound(&still, &who);
            assert_clean(asset, &p, &still, &who);

            p.action.shoulder = [44.0, -30.0];
            p.action.elbow = [85.0, 20.0];
            p.action.thigh = [38.0, -14.0];
            p.action.knee = [52.0, 24.0];
            p.action.lean = 12.0;
            let moved = draft(asset, &p);
            assert_sound(&moved, &who);
            assert_clean(asset, &p, &moved, &who);
            assert_eq!(still.submeshes.len(), moved.submeshes.len(), "{who}");
            for (a, b) in still.submeshes.iter().zip(&moved.submeshes) {
                assert_eq!(a.name, b.name, "{who}");
                assert_eq!(a.vertices.len(), b.vertices.len(), "{who} {}", a.name);
                assert_eq!(a.indices, b.indices, "{who} {}", a.name);
            }
        }
    }
}

#[test]
fn everyday_characters_are_adults_with_a_look_of_their_own() {
    let asset = asset("female");
    let all: Vec<_> = Outfit::ALL
        .iter()
        .map(|&kind| (kind, CausalDeformParams::everyday(kind)))
        .collect();
    for (i, (kind, p)) in all.iter().enumerate() {
        let who = format!("{kind:?}");
        assert!(!p.youthful(), "{who}: the figure stays adult and editable");
        assert_eq!(p.closet(), Some(&Closet::outfit(*kind)));
        assert!(p.design.adult && p.hair_design() == p.hair);
        let ch = draft(asset, p);
        assert_sound(&ch, &who);
        assert_clean(asset, p, &ch, &who);
        assert!(ch
            .submeshes
            .iter()
            .any(|sm| sm.layer == SubmeshLayer::L3HairSculpted && !sm.indices.is_empty()));
        for (_, other) in &all[..i] {
            assert!(!p.hair.cut_like(&other.hair));
            assert_ne!(p.hair_color_linear, other.hair_color_linear);
            assert_ne!(p.eye_hue_deg, other.eye_hue_deg);
        }
    }
}

/// The measure behind all the other tests is not blind.
#[test]
fn a_garment_that_sinks_in_is_noticed() {
    let asset = asset("female");
    let p = dressed(Outfit::Casual);
    let good = draft(asset, &p);
    assert_clean(asset, &p, &good, "as worn");
    let shifted = |part: Part, by: Vec3| {
        let mut ch = good.clone();
        let own = |sm: &&mut EvaluatedSculptedSubmesh| {
            sm.vertices.first().map(|v| v.part_id) == Some(part as u32)
        };
        let sm = ch.submeshes.iter_mut().find(own).unwrap();
        for v in &mut sm.vertices {
            v.pos += by;
        }
        ch.cloth_clashes(asset, &p.closet)
    };
    // A sleeve goes into the arm, and the shirt behind the waistband.
    let [skin, _] = shifted(Part::SleeveLeft, Vec3::new(0.0, 0.0, -0.030));
    assert!(skin.deep > 0.008 && skin.part == 271, "{skin:?}");
    let [_, cloth] = shifted(Part::Top, Vec3::new(0.0, 0.0, -0.022));
    assert!(cloth.deep > 0.008 && cloth.part == 270, "{cloth:?}");
}

#[test]
fn clothes_fit_every_figure() {
    type Figure = (&'static str, fn(&mut CausalDeformParams));
    const FIGURES: [Figure; 9] = [
        ("tall", |p| (p.height_delta, p.leg_length) = (0.20, 0.8)),
        ("short", |p| (p.height_delta, p.leg_length) = (-0.11, -0.8)),
        ("large feet", |p| p.foot_size = 1.0),
        ("small feet", |p| p.foot_size = -1.0),
        ("heavy", |p| {
            (p.body_fat, p.belly_size, p.waist_fat) = (1.0, 1.0, 1.0);
            (p.thigh_fat, p.arm_fat) = (1.0, 1.0);
        }),
        ("strong", |p| (p.muscle_mass, p.shoulder_width) = (1.0, 0.8)),
        ("slender", |p| {
            (p.body_fat, p.muscle_mass) = (-0.8, -0.6);
            (p.waist_width, p.pelvis_width, p.shoulder_width) = (-0.8, -0.6, -0.25);
        }),
        ("curves", |p| {
            p.set_bust(studio_schema::BustPreset::Large);
            (p.glute_volume, p.glute_width, p.pelvis_width) = (1.0, 0.8, 0.8);
        }),
        ("long arms", |p| {
            (p.arm_length, p.hand_size, p.torso_length) = (0.8, 0.8, 0.8);
        }),
    ];
    let failures: Vec<String> = std::thread::scope(|threads| {
        let mut work = Vec::new();
        for sex in ["female", "male"] {
            let asset = std::sync::Arc::new(asset(sex));
            for (name, shape) in FIGURES {
                let asset = asset.clone();
                work.push(threads.spawn(move || {
                    let mut out = String::new();
                    for &kind in Outfit::ALL {
                        let who = format!("{sex} {name} {kind:?}");
                        let mut p = dressed(kind);
                        shape(&mut p);
                        let ch = draft(&asset, &p);
                        assert_sound(&ch, &who);
                        let [skin, cloth] = ch.cloth_clashes(&asset, &p.closet);
                        if skin.deep >= 0.002 || cloth.deep >= 0.006 {
                            out += &format!("{who}: skin {skin:?}, cloth {cloth:?}\n");
                        }
                    }
                    out
                }));
            }
        }
        work.into_iter().map(super::joined).collect()
    });
    let failures = failures.concat();
    assert!(failures.is_empty(), "\n{failures}");
}

#[test]
fn every_top_combines_with_every_bottom_shoe_and_hat() {
    let asset = asset("female");
    std::thread::scope(|threads| {
        for (i, &top) in Top::ALL.iter().enumerate() {
            let asset = &asset;
            threads.spawn(move || {
                for (k, &bottom) in Bottom::ALL.iter().enumerate() {
                    let mut p = dressed(Outfit::Casual);
                    // Everything else changes along, so all of it is met.
                    let pick = i + k;
                    p.closet.top = top;
                    p.closet.bottom = bottom;
                    p.closet.shoes = Shoes::ALL[pick % Shoes::ALL.len()];
                    p.closet.socks = Socks::ALL[(pick + i) % Socks::ALL.len()];
                    p.closet.hat = Headwear::ALL[(pick + k) % Headwear::ALL.len()];
                    p.closet.wrists = [0, 2].map(|d| Wrist::ALL[(pick + d) % Wrist::ALL.len()]);
                    p.closet.tucked = pick % 2 == 0;
                    let slide = [-1.0, 0.0, 1.0][pick % 3];
                    p.closet.fit = slide;
                    p.closet.length = -slide;
                    p.closet.sleeves = [0.0, -0.6, 0.4][k % 3];
                    p.closet.ease = [0.5, -1.0, 1.0][k % 3];
                    p.closet.drop = [1.0, -1.0, 0.0][i % 3];
                    let who = format!("{:?}", p.closet);
                    let ch = draft(asset, &p);
                    assert_sound(&ch, &who);
                    assert_clean(asset, &p, &ch, &who);

                    let mut expected = Vec::new();
                    let c = &p.closet;
                    if top != Top::None {
                        expected.push(270);
                        if top != Top::Tank {
                            expected.extend([271, 272]);
                        }
                    }
                    if bottom.is_skirt() {
                        expected.push(276);
                    } else if bottom != Bottom::None {
                        expected.extend([273, 274, 275]);
                    }
                    if c.shoes != Shoes::None {
                        expected.extend([277, 278]);
                    }
                    if c.hat != Headwear::None {
                        expected.push(279);
                    }
                    let wrists = c.wrists.iter().zip([280, 281]);
                    expected.extend(wrists.filter(|(w, _)| **w != Wrist::None).map(|(_, id)| id));
                    if c.socks != Socks::None {
                        expected.extend([282, 283]);
                    }
                    let open = matches!(top, Top::None | Top::Cardigan);
                    if open || bottom.is_skirt() || bottom == Bottom::None {
                        expected.push(284);
                    }
                    // What nobody can see is not there: the seat below a long
                    // top, and socks that end inside a high shoe.
                    let high = matches!(c.shoes, Shoes::HighTops | Shoes::Boots);
                    let long =
                        matches!(bottom, Bottom::Jeans | Bottom::WidePants | Bottom::Leggings);
                    let hidden = |id: &u32| match id {
                        273 => !open && !c.tucked && c.length > 0.0,
                        282 | 283 => high && (c.socks == Socks::Crew || long),
                        _ => false,
                    };
                    let seen = ids(&ch);
                    assert!(
                        seen.iter().all(|id| expected.contains(id)),
                        "{who} {seen:?}"
                    );
                    expected.retain(|id| !seen.contains(id) && !hidden(id));
                    assert_eq!(expected, [], "{who} {seen:?}");
                }
            });
        }
    });
}

#[test]
fn a_measure_is_offered_exactly_where_it_changes_the_clothes() {
    let plain = Closet::outfit(Outfit::Casual);
    let mut all = Vec::new();
    for &bottom in Bottom::ALL {
        for top in [Top::None, Top::Tank] {
            all.push(Closet {
                top,
                bottom,
                ..plain
            });
        }
    }
    for &top in Top::ALL {
        for (bottom, tucked) in [
            (Bottom::Jeans, false),
            (Bottom::LongSkirt, true),
            (Bottom::None, true),
        ] {
            all.push(Closet {
                top,
                bottom,
                tucked,
                ..plain
            });
        }
    }
    std::thread::scope(|s| {
        for part in all.chunks(all.len().div_ceil(8)) {
            s.spawn(move || {
                let asset = asset("female").clone();
                let wear = |closet: Closet| {
                    let p = CausalDeformParams {
                        closet,
                        ..dressed(Outfit::Casual)
                    };
                    draft(&asset, &p)
                };
                for &closet in part {
                    for what in ClosetMeasure::ALL {
                        let [a, b] = [-1.0, 1.0].map(|v| {
                            let mut closet = closet;
                            *closet.measure(what) = v;
                            wear(closet)
                        });
                        let moved = |(a, b): (&EvaluatedSculptedSubmesh, _)| {
                            let b: &EvaluatedSculptedSubmesh = b;
                            let pairs = a.vertices.iter().zip(&b.vertices);
                            a.vertices.len() != b.vertices.len()
                                || pairs.clone().any(|(a, b)| a.pos.distance(b.pos) > 0.005)
                        };
                        let changed = worn(&a).count() != worn(&b).count()
                            || worn(&a).zip(worn(&b)).any(moved);
                        let offered = closet.answers_to(what);
                        assert_eq!(changed, offered, "{what:?} of {closet:?}");
                    }
                }
            });
        }
    });
}

#[test]
fn skin_is_left_out_only_where_cloth_covers_it() {
    let asset = asset("female");
    for &kind in Outfit::ALL {
        let mut p = dressed(kind);
        p.design.adult = true;
        let ch = draft(asset, &p);
        let open = skin(&ch);
        p.choose_outfit(1);
        let bare = draft(asset, &p);
        let whole = skin(&bare);
        assert_eq!(open.vertices.len(), whole.vertices.len());
        let (some, all) = (open.indices.len(), whole.indices.len());
        assert!(
            some < all * 4 / 5 && some > all / 4,
            "{kind:?}: {some} of {all}"
        );

        // Everything that is gone has cloth within reach in front of it.
        let cloth: Vec<Vec3> = worn(&ch)
            .flat_map(|sm| sm.vertices.iter().map(|v| v.pos))
            .collect();
        let left: std::collections::HashSet<&[u32]> = open.indices.chunks_exact(3).collect();
        let gone = whole.indices.chunks_exact(3).filter(|t| !left.contains(t));
        for t in gone.step_by(23) {
            let v = [0, 1, 2].map(|k| &open.vertices[t[k] as usize]);
            let at = (v[0].pos + v[1].pos + v[2].pos) / 3.0;
            let near = cloth
                .iter()
                .map(|p| p.distance(at))
                .fold(f32::MAX, f32::min);
            assert!(near < 0.10, "{kind:?}: bare at {at}, cloth {near} away");
        }
    }
}

/// The layer under a cardigan used to come through it when the arms moved.
#[test]
fn a_cardigan_shows_the_layer_below_only_in_its_opening() {
    for sex in ["female", "male"] {
        let asset = asset(sex);
        let mut p = dressed(Outfit::Smart);
        assert_eq!(p.closet.top, Top::Cardigan);
        let base = |p: &CausalDeformParams| -> Vec<Vec3> {
            let ch = draft(asset, p);
            let base = worn(&ch).find(|sm| sm.vertices[0].part_id == 284).unwrap();
            base.vertices.iter().map(|v| v.pos).collect()
        };
        let chest = |v: &&Vec3| (1.10..1.30).contains(&v.y);
        let below = base(&p);
        let seen: Vec<_> = below.iter().filter(chest).collect();
        assert!(seen.iter().any(|v| v.x.abs() < 0.01 && v.z > 0.0), "{sex}");
        for v in seen {
            assert!(v.x.abs() < 0.15 && v.z > 0.0, "{sex}: {v} is never seen");
        }
        // Without the cardigan the same layer goes all the way round.
        p.closet.top = Top::None;
        assert!(base(&p).iter().filter(chest).any(|v| v.z < -0.05), "{sex}");
    }
}

#[test]
fn hats_keep_the_hair_inside() {
    let asset = asset("female");
    for scheme in [Scheme::Peony, Scheme::Lotus] {
        for &hat in &Headwear::ALL[1..] {
            let mut p = CausalDeformParams::illustrated(scheme);
            p.choose_closet(Outfit::Casual);
            p.closet.hat = hat;
            let ch = draft(asset, &p);
            assert_sound(&ch, "hat");
            let out = ch.hair_through_hat();
            assert!(out.deep < 0.004, "{scheme:?} {hat:?}: {out:?}");
        }
    }
}

#[test]
fn the_drawing_follows_colours_but_not_the_fit() {
    let mut p = dressed(Outfit::Street);
    let key = Atlas::key(&p);
    (p.closet.fit, p.closet.ease) = (-0.7, 0.9);
    assert_eq!(Atlas::key(&p), key, "a wider cut needs no new drawing");
    for change in [
        (|c| c.dyes[Dye::Trim as usize] = [0.1, 0.5, 0.2]) as fn(&mut Closet),
        |c| c.prints = [Print::Stripes, Print::Plain],
        |c| c.top = Top::Sweater,
        |c| c.bottom = Bottom::Jeans,
        |c| c.hat = Headwear::Beanie,
        |c| c.length = 0.6,
    ] {
        let mut other = p.clone();
        change(&mut other.closet);
        assert_ne!(Atlas::key(&other), key, "{:?}", other.closet);
    }
    // The colours of designed hair lie on the same sheet.
    let mut hair = CausalDeformParams::illustrated(Scheme::Peony);
    hair.hair_style = CausalDeformParams::DESIGNED_HAIR;
    let key = Atlas::key(&hair);
    hair.hair_color_linear = [0.7, 0.5, 0.2, 1.0];
    assert_ne!(Atlas::key(&hair), key);
}

#[test]
fn cloth_ends_with_the_limb() {
    let asset = asset("female");
    let mut p = dressed(Outfit::Cozy);
    p.closet.bottom = Bottom::Jeans;
    p.closet.shoes = Shoes::Sneakers;
    p.closet.wrists = [Wrist::Watch; 2];
    let whole = draft(asset, &p);
    assert_eq!(
        ids(&whole),
        [270, 271, 272, 273, 274, 275, 277, 278, 279, 280, 281, 282, 283]
    );
    p.limb_presence = [
        LimbState::Stump,
        LimbState::Full,
        LimbState::Full,
        LimbState::Stump,
    ];
    let part = draft(asset, &p);
    assert_sound(&part, "limbs");
    assert_eq!(
        ids(&part),
        [270, 271, 272, 273, 274, 275, 277, 279, 281, 282]
    );
    let lowest = |ch: &EvaluatedSculptedCharacter, id: Part| {
        let sm = worn(ch)
            .find(|sm| sm.vertices[0].part_id == id as u32)
            .unwrap();
        sm.vertices.iter().map(|v| v.pos.y).fold(f32::MAX, f32::min)
    };
    assert!(lowest(&part, Part::SleeveLeft) > lowest(&whole, Part::SleeveLeft) + 0.15);
    assert!(lowest(&part, Part::LegRight) > lowest(&whole, Part::LegRight) + 0.35);
    assert!((lowest(&part, Part::LegLeft) - lowest(&whole, Part::LegLeft)).abs() < 0.002);
}

#[test]
fn costume_pieces_replace_the_closet() {
    use super::super::super::atelier::Garment;
    let mut p = dressed(Outfit::Smart);
    assert!(p.closet().is_some());
    p.toggle_piece(Garment::Jacket);
    assert!(p.closet().is_none() && p.wears(Garment::Jacket));
    p.choose_closet(Outfit::Active);
    assert!(p.closet().is_some() && !p.wears(Garment::Jacket));
}

/// The nape has a hollow in the middle that used to pull the edge down.
#[test]
fn collars_lie_evenly_around_the_nape() {
    for sex in ["female", "male"] {
        let asset = asset(sex);
        for top in [Top::Tee, Top::Sweater, Top::Cardigan, Top::Hoodie] {
            let mut p = dressed(Outfit::Casual);
            p.closet.top = top;
            let ch = draft(asset, &p);
            let cloth = worn(&ch).find(|sm| sm.vertices[0].part_id == Part::Top as u32);
            // The highest point of the cloth in strips of 15 mm, left to right.
            let mut edge = [f32::MIN; 5];
            for v in &cloth.unwrap().vertices {
                let strip = ((v.pos.x + 0.0375) / 0.015).floor();
                if v.pos.z < -0.02 && (0.0..5.0).contains(&strip) {
                    edge[strip as usize] = edge[strip as usize].max(v.pos.y);
                }
            }
            for pair in edge.windows(2) {
                let step = (pair[0] - pair[1]).abs();
                assert!(step < 0.007, "{sex} {top:?} {edge:?}");
            }
            let sag = 0.5 * (edge[0] + edge[4]) - edge[2];
            assert!(sag.abs() < 0.009, "{sex} {top:?} {edge:?}");
        }
    }
}

/// Over the knob of the ankle both sides of a shaft used to fall together, and
/// the dark lining came through the leather.
#[test]
fn a_shaft_keeps_its_lining_behind_the_leather() {
    let turned = [Hue::Dark.uv(), Hue::Trim.uv(), Dab::Deep.uv()];
    for sex in ["female", "male"] {
        for shoes in [Shoes::HighTops, Shoes::Boots] {
            let mut p = dressed(Outfit::Casual);
            p.closet.shoes = shoes;
            let ch = draft(asset(sex), &p);
            for side in [Part::ShoeLeft, Part::ShoeRight] {
                let shoe = worn(&ch).find(|sm| sm.vertices[0].part_id == side as u32);
                let v = &shoe.unwrap().vertices;
                // Both sides are cut alike, so each point has its partner. The
                // roll at the top lies around the edge of both.
                let top = v.iter().map(|v| v.pos.y).fold(0.0, f32::max);
                let shaft = 0.10..top - 0.02;
                let inside = |v: &&EvaluatedVertex| v.uv == turned[0] && shaft.contains(&v.pos.y);
                let gap = |at: Vec3| {
                    v.iter()
                        .filter(|v| !turned.contains(&v.uv))
                        .fold(f32::MAX, |least, v| least.min(v.pos.distance(at)))
                };
                let least = v.iter().filter(inside).map(|v| gap(v.pos));
                let least = least.fold(f32::MAX, f32::min);
                assert!(
                    (0.0015..0.02).contains(&least),
                    "{sex} {shoes:?} {side:?}: {least}"
                );
            }
        }
    }
}
