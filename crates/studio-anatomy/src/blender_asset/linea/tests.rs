use super::super::{
    atelier::Digit, deform_sculpted_character, EvaluatedSculptedCharacter, MeshDetailLevel,
    SculptedCharacterAsset,
};
use super::*;
use std::path::Path;
fn load(sex: &str) -> SculptedCharacterAsset {
    SculptedCharacterAsset::load_studio(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../assets/characters/{sex}_canon.abcs")),
    )
    .unwrap()
}
fn params() -> CausalDeformParams {
    let mut p = CausalDeformParams::default();
    p.design.adult = true;
    p.hair_style = 0;
    p.choose_outfit(CausalDeformParams::LINEA);
    p
}
fn render(asset: &SculptedCharacterAsset, p: &CausalDeformParams) -> EvaluatedSculptedCharacter {
    deform_sculpted_character(asset, p, MeshDetailLevel::Standard)
}

#[test]
fn linea_hem_at_bent_fingers() {
    for sex in ["male", "female"] {
        let asset = load(sex);
        for id in [1, 2, 3, 22, 23, 24] {
            let mut p = params();
            p.linea.look.set(Slot::Top, id);
            p.linea.look.pull = 1.;
            let ch = render(&asset, &p);
            let finger = |digit: Digit| {
                let i = asset
                    .bones
                    .iter()
                    .position(|b| b.name == digit.tip(false))
                    .unwrap();
                ch.pose.mats[i].transform_point3(asset.bones[i].tail_rest)
            };
            let held = finger(Digit::Thumb).lerp(finger(Digit::Index), 0.5);
            let tee = ch
                .submeshes
                .iter()
                .find(|m| m.name.starts_with("LINEA"))
                .unwrap();
            let nearest = tee
                .vertices
                .iter()
                .map(|v| v.pos.distance(held))
                .fold(f32::INFINITY, f32::min);
            assert!(
                nearest < 0.002,
                "{sex} {id} distance {nearest} hand {held:?}"
            );
        }
    }
}

#[test]
fn linea_every_cut_fits_both_rigs_with_valid_geometry() {
    for sex in ["male", "female"] {
        let asset = load(sex);
        let mut seen = [false; 39];
        for slot in Slot::ALL {
            for &id in &slot.items()[1..] {
                assert!(!seen[id as usize]);
                seen[id as usize] = true;
                let mut p = params();
                p.linea.look.set(slot, id);
                let ch = render(&asset, &p);
                let pieces: Vec<_> = ch
                    .submeshes
                    .iter()
                    .filter(|s| s.name.starts_with("LINEA"))
                    .collect();
                assert!(pieces.len() >= 2, "{sex} {id}");
                if slot == Slot::Underwear {
                    assert_eq!(pieces.len(), if sex == "male" { 2 } else { 4 });
                }
                for mesh in pieces {
                    assert!(mesh.indices.len() > 3 && mesh.indices.len().is_multiple_of(3));
                    assert!(
                        mesh.vertices.iter().all(|v| v.pos.is_finite()
                            && v.normal.is_normalized()
                            && v.uv.is_finite()
                            && v.pos.length() < 2.5),
                        "{sex} {id} {}",
                        mesh.name
                    );
                }
            }
        }
        assert!(seen[1..].iter().all(|&yes| yes));
    }
}

#[test]
fn linea_mixed_underwear_only_switches_the_female_top() {
    for sex in ["female", "male"] {
        let asset = load(sex);
        let mut p = params();
        p.linea.look.set(Slot::Underwear, 37);
        p.linea.look.cycle_underwear_top(true);
        let mesh_names = |p: &CausalDeformParams| {
            render(&asset, p)
                .submeshes
                .into_iter()
                .filter(|m| m.name.starts_with("LINEA"))
                .map(|m| m.name)
                .collect::<Vec<_>>()
        };
        let mut expected = vec!["LINEA 37 Noir / 1", "LINEA 37 Noir / 2"];
        if sex == "female" {
            expected.extend(["LINEA 38 Neige / 3", "LINEA 38 Neige / 4"]);
        }
        assert_eq!(mesh_names(&p), expected);
        p.linea.look.set(Slot::Top, 22);
        let covered = mesh_names(&p);
        assert!(covered.iter().any(|m| m.starts_with("LINEA 37")));
        assert!(covered.iter().all(|m| !m.starts_with("LINEA 38")));
        p.linea.look.set(Slot::Shorts, 9);
        assert!(mesh_names(&p).iter().all(|m| !m.starts_with("LINEA 37")));
    }
}

#[test]
fn atlas_is_opt_in_and_hidden_by_covering_clothes() {
    for sex in ["male", "female"] {
        let asset = load(sex);
        let mut p = params();
        let atlas =
            |s: &EvaluatedSculptedCharacter| s.submeshes.iter().any(|m| m.name == "ATLAS 04");
        let plain = render(&asset, &p);
        assert!(!atlas(&plain));
        p.linea.anatomy.enabled = true;
        let active = render(&asset, &p);
        assert!(atlas(&active));
        let patch = |ch: &EvaluatedSculptedCharacter| {
            ch.submeshes
                .iter()
                .find(|m| m.name == "ATLAS 04")
                .unwrap()
                .vertices
                .iter()
                .map(|v| v.pos)
                .collect::<Vec<_>>()
        };
        let base = patch(&active);
        assert!(base.len() > 25000);
        p.linea.offsets[2] = Vec3::X * 0.001;
        let moved = patch(&render(&asset, &p));
        let max = base
            .iter()
            .zip(moved)
            .map(|(a, b)| a.distance(b))
            .fold(0., f32::max);
        assert!((0.0007..=0.00101).contains(&max));
        p.linea.look.set(Slot::Underwear, 37);
        assert!(!atlas(&render(&asset, &p)));
        p.linea.look.set(Slot::Underwear, 0);
        p.head_size = 0.20;
        assert!(atlas(&render(&asset, &p)));
        p.design.drawn = true;
        assert!(atlas(&render(&asset, &p)));
        p.design.drawn = false;
        p.head_size = 0.;
        p.linea.anatomy.enabled = false;
        let reset = render(&asset, &p);
        assert_eq!(plain.total_tris, reset.total_tris);
        assert_eq!(plain.causal_hashes.l3, reset.causal_hashes.l3);
    }
}

#[test]
fn linea_print_uses_pattern_and_does_not_repaint_the_threads() {
    let asset = load("female");
    let mut p = params();
    p.linea.look.set(Slot::Top, 22);
    let before = render(&asset, &p);
    assert!(Print::from_rgba(Vec::new()).is_none());
    p.linea.prints[0] = Print::from_rgba(vec![[255, 0, 0, 255]; Print::SIDE * Print::SIDE]);
    let after = render(&asset, &p);
    assert_ne!(before.causal_hashes.l3, after.causal_hashes.l3);
    let mut found = 0;
    for (a, b) in before.submeshes.iter().zip(&after.submeshes) {
        if a.name.starts_with("LINEA") {
            if found == 0 {
                assert!(b.vertices.iter().all(|v| v.color == [1., 0., 0., 1.]));
            } else {
                assert!(a
                    .vertices
                    .iter()
                    .zip(&b.vertices)
                    .all(|(u, v)| u.color == v.color));
            }
            found += 1;
        }
    }
    assert_eq!(found, 2);
}
