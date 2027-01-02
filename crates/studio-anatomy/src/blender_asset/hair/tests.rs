use super::super::couture::tests::asset;
use super::super::couture::{Atlas, Scheme};
use super::super::*;
use super::*;
use std::f32::consts::TAU;

fn worn(style: u8) -> CausalDeformParams {
    CausalDeformParams {
        hair_style: style,
        ..Default::default()
    }
}

fn designed(hair: HairDesign) -> CausalDeformParams {
    CausalDeformParams {
        hair,
        ..worn(CausalDeformParams::DESIGNED_HAIR)
    }
}

/// The three kinds of heads the studio has, and a doll's face on the head of a
/// mannequin.
fn heads() -> Vec<(&'static str, Face, CausalDeformParams)> {
    let mut adult = worn(5);
    adult.design.adult = true;
    let mut doll = CausalDeformParams::illustrated(Scheme::Peony);
    (doll.hair_style, doll.hair) = (5, HairDesign::default());
    let mut plain = worn(5);
    plain.design.drawn = true;
    vec![
        ("female", Face::Adult, adult.clone()),
        ("male", Face::Adult, adult),
        ("female", Face::Doll, doll),
        ("female", Face::Doll, plain),
    ]
}

fn hair(ch: &EvaluatedSculptedCharacter) -> Option<&EvaluatedSculptedSubmesh> {
    let mut all = ch.submeshes.iter().filter(|s| s.material_id == PAINTED);
    let first = all.next();
    assert!(all.next().is_none(), "one mesh carries all locks");
    first
}

fn every_choice() -> impl Iterator<Item = HairDesign> {
    Bangs::ALL.into_iter().flat_map(|bangs| {
        Sides::ALL.into_iter().flat_map(move |sides| {
            Back::ALL.into_iter().map(move |back| HairDesign {
                bangs,
                sides,
                back,
                ..HairDesign::default()
            })
        })
    })
}

#[test]
fn ready_cuts_differ_in_length_and_a_bare_head_has_no_hair() {
    for name in ["female", "male"] {
        let asset = asset(name);
        let mut last = f32::MAX;
        for style in 0..=3 {
            let p = worn(style);
            let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Standard);
            let Some(mesh) = hair(&ch) else {
                assert!(style == 0 && asset.tress(&p).is_none());
                continue;
            };
            let guides = &asset.tress(&p).unwrap().guides;
            assert!(guides.iter().any(|g| g.zone == Zone::Back));
            let tip = mesh.vertices.iter().map(|v| v.pos.y);
            let tip = tip.fold(f32::MAX, f32::min);
            assert!(last - tip > 0.045, "{name} style {style}, tip {tip}");
            last = tip;
        }
    }
}

#[test]
fn every_combination_is_sound_and_leaves_the_eyes_free() {
    for (name, face, base) in heads() {
        let asset = asset(name);
        let ch = deform_sculpted_character(asset, &base, MeshDetailLevel::Draft);
        // The middle of both eyes, seen from the front.
        let drawn = ch
            .submeshes
            .iter()
            .find(|s| s.name.contains("Drawn | Eyes"));
        let eyes = [1.0, -1.0].map(|side| {
            let all = drawn.unwrap().vertices.iter().map(|v| v.pos);
            let one: Vec<_> = all.filter(|p| p.x * side > 0.0).collect();
            one.iter().sum::<Vec3>() / one.len() as f32
        });
        for hair in every_choice() {
            let look = CausalDeformParams {
                hair,
                ..base.clone()
            };
            let tress = asset.tress(&look).unwrap();
            let who = format!(
                "{name} {face:?} {:?} {:?} {:?}",
                hair.bangs, hair.sides, hair.back
            );
            let sound = |v: &SculptedVertex| v.pos.is_finite() && v.uv.is_finite();
            assert!(tress.vertices.iter().all(sound), "{who}");
            let count = tress.vertices.len();
            assert!((1_000..40_000).contains(&count), "{who}: {count}");
            assert!(tress.indices.iter().all(|&i| (i as usize) < count));
            assert!(tress.guides.len() <= 64, "{who}: {}", tress.guides.len());
            assert!(tress
                .guides
                .iter()
                .all(|g| g.length() > 0.02 && g.girth > 0.0));
            for v in &tress.vertices {
                let [id, _, node, _] = v.aux;
                assert!(id as usize <= tress.guides.len());
                assert!((0.0..=(NODES - 1) as f32).contains(&node) && (id > 0.0 || node == 0.0));
            }
            // Nothing hangs over the middle of an iris, from the front or
            // from the side.
            for t in tress.indices.chunks_exact(3) {
                let p = [0, 1, 2].map(|k| tress.vertices[t[k] as usize].pos);
                for eye in &eyes {
                    let eye = eye - Vec3::Y * (ch.eye_world_y - asset.face_landmarks.eye_l.y);
                    let covered = |flat: fn(Vec3) -> Vec2| {
                        let edge = |a: Vec3, b: Vec3| flat(b - a).perp_dot(flat(eye - a));
                        let w = [edge(p[0], p[1]), edge(p[1], p[2]), edge(p[2], p[0])];
                        w.iter().all(|v| *v > 0.0) || w.iter().all(|v| *v < 0.0)
                    };
                    let front = p[0].z > eye.z && covered(|p| p.truncate());
                    let near = p[0].x * eye.x.signum() > eye.x.abs();
                    let side = near && covered(|p| Vec2::new(p.z, p.y));
                    assert!(!front && !side, "{who} covers an eye: {front} {side}");
                }
            }
        }
    }
}

#[test]
fn the_scalp_never_shows_through_loose_or_tied_hair() {
    for (name, face, base) in heads() {
        let asset = asset(name);
        let skull = asset.skull(face).unwrap();
        for hair in every_choice() {
            let look = CausalDeformParams {
                hair,
                ..base.clone()
            };
            let tress = asset.tress(&look).unwrap();
            // The outermost hair in each direction over the hairline.
            let mut cover = [[0.0_f32; 36]; 6];
            for v in &tress.vertices {
                let d = v.pos - skull.centre;
                let (yaw, polar) = angles(d);
                if let Some(row) = cover.get_mut((polar / 10.0) as usize) {
                    let cell = &mut row[(yaw.rem_euclid(360.0) / 10.0) as usize % 36];
                    *cell = cell.max(d.length() * 1000.0 - skull.at(yaw, polar));
                }
            }
            for (j, row) in cover.iter().enumerate().skip(1) {
                for (i, &over) in row.iter().enumerate() {
                    let yaw = (10.0 * i as f32 + 5.0 + 180.0) % 360.0 - 180.0;
                    // The forehead begins at 60 degrees from the crown.
                    if j < 5 || yaw.abs() > 70.0 {
                        let who = (name, face, hair.bangs, hair.sides, hair.back);
                        assert!(over > 0.5, "{who:?} at {j} {yaw}: {over}");
                    }
                }
            }
        }
    }
}

#[test]
fn sliders_change_what_they_are_named_after() {
    // A copy remembers nothing of what other tests have asked for.
    let asset = asset("female").clone();
    let base = HairDesign {
        back: Back::Long,
        ..HairDesign::default()
    };
    let cut = |edit: &dyn Fn(&mut HairDesign)| {
        let mut d = base;
        edit(&mut d);
        asset.tress(&designed(d)).unwrap()
    };
    let lowest = |t: &Tress, zone: Zone| {
        let ends = t.guides.iter().filter(|g| g.zone == zone);
        ends.map(|g| g.rest[NODES - 1].y).fold(f32::MAX, f32::min)
    };
    let width = |t: &Tress| {
        let x = t.vertices.iter().map(|v| v.pos).filter(|p| p.y > 1.52);
        x.map(|p| p.x).fold(0.0, f32::max)
    };
    let plain = cut(&|_| {});
    let longer = cut(&|d| d.length = 0.9);
    assert!(lowest(&plain, Zone::Back) - lowest(&longer, Zone::Back) > 0.15);
    let locks = cut(&|d| d.temples = 0.9);
    assert!(lowest(&plain, Zone::Temple) - lowest(&locks, Zone::Temple) > 0.12);
    let fringe = cut(&|d| d.fringe = 0.8);
    assert!(lowest(&plain, Zone::Fringe) - lowest(&fringe, Zone::Fringe) > 0.008);
    let full = cut(&|d| d.volume = 1.0);
    assert!(width(&full) - width(&plain) > 0.006);
    let fine = cut(&|d| d.chunk = 0.0);
    assert!(fine.guides.len() > plain.guides.len());
    let tuft = cut(&|d| d.ahoge = 0.8);
    assert!(tuft.guides.iter().any(|g| g.zone == Zone::Crest));
    // A wave leaves the straight line, the ends stay at their height.
    let waves = cut(&|d| d.wave = 1.0);
    let bends = |t: &Tress| {
        let all = t.guides.iter().filter(|g| g.zone == Zone::Back);
        all.map(|g| g.length() / g.rest[0].distance(g.rest[NODES - 1]))
            .fold(0.0, f32::max)
    };
    assert!(bends(&waves) > bends(&plain) + 0.01);
    // The parting moves to the other side of the face.
    let mirrored = cut(&|d| d.parting = -d.parting);
    assert_ne!(mirrored.guides, plain.guides);
    // Out of range values are brought back, colours leave the cut alone.
    let wild = cut(&|d| (d.length, d.volume, d.wave) = (9.0, -4.0, f32::MAX));
    let edge = cut(&|d| (d.length, d.volume, d.wave) = (1.0, 0.0, 1.0));
    assert!(Arc::ptr_eq(&wild, &edge));
    let dyed = cut(&|d| (d.tip_color, d.fade) = ([1.0, 0.0, 0.0], 1.0));
    assert!(Arc::ptr_eq(&dyed, &cut(&|_| {})));
}

/// Loose hair in every length, with the measures that move the locks most.
fn loose() -> Vec<HairDesign> {
    let backs = [Back::Crop, Back::Bob, Back::Layers, Back::Long];
    let edits: [fn(&mut HairDesign); 7] = [
        |_| {},
        |d| (d.curl, d.volume) = (1.0, 1.0),
        |d| (d.curl, d.volume) = (-1.0, 0.0),
        |d| (d.chunk, d.length) = (0.0, 1.0),
        |d| (d.chunk, d.length) = (1.0, 0.0),
        |d| (d.wave, d.parting) = (1.0, 1.0),
        |d| d.point = 0.15,
    ];
    let all = backs.into_iter().flat_map(|back| {
        edits.iter().map(move |edit| {
            let mut design = HairDesign {
                back,
                ..HairDesign::default()
            };
            edit(&mut design);
            design
        })
    });
    all.collect()
}

/// Rings of the locks that hang from each guide, millimetres from the middle
/// of the head. The first points of a ring lie on the left side.
fn locks_of(t: &Tress) -> Vec<Vec<[Vec3; locks::RING]>> {
    rings_of(t, |i| (t.vertices[i].pos - t.skull.centre) * 1000.0)
}

/// The same with a place for every vertex.
fn rings_of(t: &Tress, at: impl Fn(usize) -> Vec3) -> Vec<Vec<[Vec3; locks::RING]>> {
    let mut all = vec![Vec::new(); t.guides.len()];
    let mut start = 0;
    while let Some(ring) = t.vertices.get(start..start + locks::RING) {
        let id = ring[0].aux[0] as usize;
        if id == 0 {
            start += 1;
            continue;
        }
        all[id - 1].push(std::array::from_fn(|k| at(start + k)));
        start += locks::RING;
    }
    all
}

/// How far a lock lies over a point, as seen from outside of the head. Zero
/// if it does not.
fn cover(lock: &[[Vec3; locks::RING]], p: Vec3) -> f32 {
    cover_from(lock, p, (p - Vec3::Y * p.y.min(0.0)).normalize())
}

/// The same as seen from the side `out`.
fn cover_from(lock: &[[Vec3; locks::RING]], p: Vec3, out: Vec3) -> f32 {
    let (u, v) = out.any_orthonormal_pair();
    let flat = |q: Vec3| Vec3::new((q - p).dot(u), (q - p).dot(v), (q - p).dot(out));
    let over = |t: [Vec3; 3]| {
        let t = t.map(flat);
        let w = [(1, 2), (2, 0), (0, 1)].map(|(a, b)| t[a].truncate().perp_dot(t[b].truncate()));
        let whole = w[0] + w[1] + w[2];
        let inside = w.iter().all(|w| *w > 0.0) || w.iter().all(|w| *w < 0.0);
        if inside {
            (w[0] * t[0].z + w[1] * t[1].z + w[2] * t[2].z) / whole
        } else {
            0.0
        }
    };
    let faces = lock.windows(2).flat_map(|rings| {
        (0..locks::RING).flat_map(move |k| {
            let n = (k + 1) % locks::RING;
            let [a, b] = [rings[0], rings[1]];
            [[a[k], a[n], b[n]], [a[k], b[n], b[k]]]
        })
    });
    faces.map(over).fold(0.0, f32::max)
}

/// The loose locks of the back, from the inner layer to the outer one, and
/// in each from the face to the middle.
fn layers_of(t: &Tress) -> Vec<Vec<usize>> {
    let mut layers: Vec<Vec<usize>> = Vec::new();
    let mut last = 0.0;
    for (i, g) in t.guides.iter().enumerate() {
        if g.zone != Zone::Back {
            continue;
        }
        let aside = angles(g.rest[0] - t.skull.centre).0.abs() - 180.0;
        if layers.is_empty() || aside < last - 20.0 {
            layers.push(Vec::new());
        }
        layers.last_mut().unwrap().push(i);
        last = aside;
    }
    layers
}

#[test]
fn points_of_upper_locks_lie_on_the_layers_under_them() {
    let asset = asset("female").clone();
    for design in loose() {
        let t = asset.tress(&designed(design)).unwrap();
        let (locks, layers) = (locks_of(&t), layers_of(&t));
        assert!(layers.len() >= 2, "{design:?}");
        for (n, layer) in layers.iter().enumerate().skip(1) {
            for &i in layer {
                // The line in the middle of the outside, and the very end.
                let ends = locks[i].iter().rev().take(6).map(|ring| ring[3]);
                for p in ends {
                    let inner = layers[..n].iter().flatten();
                    let sunk = inner.map(|&k| cover(&locks[k], p)).fold(0.0, f32::max);
                    assert!(
                        sunk < 0.3,
                        "{design:?}: lock {i} of layer {n} is {sunk} mm deep at {p}"
                    );
                }
            }
        }
    }
}

#[test]
fn neighbours_overlap_like_tiles() {
    let asset = asset("female").clone();
    for design in loose() {
        let t = asset.tress(&designed(design)).unwrap();
        let locks = locks_of(&t);
        // The innermost layer is out of sight.
        for layer in &layers_of(&t)[1..] {
            let yaw = |i: usize| angles(locks[i][locks[i].len() / 2][3]).0.rem_euclid(360.0);
            for (n, &i) in layer.iter().enumerate() {
                // The next lock on the same side on the way to the face.
                let side = (yaw(i) - 180.0).signum();
                let outer = layer[..n]
                    .iter()
                    .filter(|&&k| (yaw(k) - yaw(i)) * side > 0.0);
                let Some(&next) = outer.min_by(|&&a, &&b| {
                    let far = |k: usize| (yaw(k) - yaw(i)).abs();
                    far(a).total_cmp(&far(b))
                }) else {
                    continue;
                };
                let edge = if side > 0.0 { 0 } else { locks::RING / 2 };
                let rings = &locks[i];
                let part = rings.len() / 5..rings.len() * 4 / 5;
                let deep: Vec<_> = part.map(|k| cover(&locks[next], rings[k][edge])).collect();
                let share = deep.iter().filter(|d| **d > 1.0).count() as f32 / deep.len() as f32;
                assert!(share < 0.15, "{design:?}: {i} under {next} by {deep:.1?}");
            }
        }
    }
}

#[test]
fn rings_of_a_lock_never_run_into_each_other() {
    let asset = asset("female").clone();
    let tied = every_choice().filter(|d| d.back.is_tied() && d.sides == Sides::Locks);
    for design in loose().into_iter().chain(tied) {
        let t = asset.tress(&designed(design)).unwrap();
        for (i, rings) in locks_of(&t).iter().enumerate() {
            let middle = |ring: &[Vec3; locks::RING]| ring.iter().sum::<Vec3>() / ring.len() as f32;
            for w in rings.windows(2) {
                let way = middle(&w[1]) - middle(&w[0]);
                let least = w[0].iter().zip(&w[1]).map(|(a, b)| (*b - *a).dot(way));
                let least = least.fold(f32::MAX, f32::min);
                assert!(
                    least > 0.0,
                    "{design:?}: guide {i} folds at {}",
                    middle(&w[0])
                );
            }
        }
    }
}

#[test]
fn a_straight_cut_has_one_length() {
    let asset = asset("female").clone();
    for back in [Back::Crop, Back::Bob, Back::Long] {
        let spread = |point: f32| {
            let design = HairDesign {
                back,
                point,
                ..HairDesign::default()
            };
            let t = asset.tress(&designed(design)).unwrap();
            // The locks over the middle of the back.
            let ends = t.guides.iter().filter(|g| g.zone == Zone::Back);
            let ends = ends.map(|g| g.rest[NODES - 1]);
            let ends = ends.filter(|p| p.x.abs() < 0.05 && p.z < t.skull.centre.z);
            let (low, high) = ends.fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
            1000.0 * (high - low)
        };
        let [straight, pointed] = [0.1, 0.9].map(spread);
        assert!(straight < 12.0, "{back:?}: {straight}");
        assert!(pointed > 2.0 * straight, "{back:?}: {straight} {pointed}");
    }
}

#[test]
fn a_setting_is_offered_exactly_where_it_changes_the_hair() {
    let all: Vec<_> = every_choice().collect();
    std::thread::scope(|s| {
        for part in all.chunks(all.len().div_ceil(8)) {
            s.spawn(move || {
                let asset = asset("female").clone();
                for (&design, what) in part
                    .iter()
                    .flat_map(|d| HairMeasure::ALL.map(|what| (d, what)))
                {
                    let [a, b] = [-1.0, 1.0].map(|v| {
                        let mut hair = design;
                        *hair.measure(what) = v;
                        designed(hair)
                    });
                    let [x, y] = [&a, &b].map(|p| asset.tress(p).unwrap());
                    let moved = |(a, b): (&SculptedVertex, &SculptedVertex)| {
                        a.pos.distance(b.pos) > 0.002 || a.uv != b.uv
                    };
                    let changed = x.vertices.len() != y.vertices.len()
                        || x.vertices.iter().zip(&y.vertices).any(moved)
                        || Atlas::key(&a) != Atlas::key(&b);
                    let offered = design.answers_to(what);
                    assert_eq!(changed, offered, "{what:?} of {design:?}");
                }
            });
        }
    });
}

#[test]
fn short_hair_grows_and_bends_as_well() {
    let asset = asset("female").clone();
    let cut = |edit: &dyn Fn(&mut HairDesign)| {
        let mut d = HairDesign::ready(HairDesign::CROP);
        edit(&mut d);
        asset.tress(&designed(d)).unwrap()
    };
    let ends = |t: &Tress| {
        let loose = t.guides.iter().filter(|g| g.zone == Zone::Back);
        let all: Vec<_> = loose.map(|g| g.rest[NODES - 1].y).collect();
        all.iter().sum::<f32>() / all.len() as f32
    };
    let [short, plain, long] = [0.0, 0.35, 1.0].map(|v| cut(&|d| d.length = v));
    assert!(ends(&short) - ends(&plain) > 0.010, "{}", ends(&short));
    assert!(ends(&plain) - ends(&long) > 0.030, "{}", ends(&long));
    let waves = cut(&|d| d.wave = 1.0);
    let aside = |(a, b): (&Guide, &Guide)| a.rest[NODES - 1].distance(b.rest[NODES - 1]);
    let pairs = plain.guides.iter().zip(&waves.guides);
    assert!(pairs.map(aside).fold(0.0, f32::max) > 0.006);
}

#[test]
fn a_cut_is_made_once_and_the_same_way_every_time() {
    let one = asset("female").clone();
    let p = designed(HairDesign::default());
    let first = one.tress(&p).unwrap();
    assert!(Arc::ptr_eq(&first, &one.tress(&p).unwrap()));
    // Styles beyond the memory push the oldest out.
    for back in Back::ALL {
        let mut other = p.clone();
        other.hair.back = back;
        one.tress(&other).unwrap();
    }
    let again = one.tress(&p).unwrap();
    assert!(!Arc::ptr_eq(&first, &again));
    let same = first.vertices.iter().zip(&again.vertices);
    assert!(same.clone().count() > 1_000 && first.indices == again.indices);
    assert!({ same }.all(|(a, b)| a.pos == b.pos && a.uv == b.uv && a.aux == b.aux));
}

#[test]
fn a_section_turns_with_its_guide_and_keeps_its_size() {
    let asset = asset("female");
    let p = designed(HairDesign {
        back: Back::Long,
        ..HairDesign::default()
    });
    let tress = asset.tress(&p).unwrap();
    // Every lock swings a quarter turn out to the side.
    let offsets: Vec<HairChain> = tress
        .guides
        .iter()
        .map(|g| {
            let turn = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
            std::array::from_fn(|i| g.rest[0] + turn * (g.rest[i] - g.rest[0]) - g.rest[i])
        })
        .collect();
    let still: Vec<_> = tress.vertices.iter().map(|v| v.pos).collect();
    let mut moved = still.clone();
    bend(&mut moved, &tress, &offsets);
    let (mut rings, mut start) = (0, 0);
    for ring in tress.vertices.chunk_by(|a, b| a.aux[..3] == b.aux[..3]) {
        let [id, _, node, _] = ring[0].aux;
        if id > 0.0 && node > 1.5 && ring.len() == locks::RING {
            rings += 1;
            let across = |p: &[Vec3]| p[start].distance(p[start + locks::RING / 2]);
            let (a, b) = (across(&still), across(&moved));
            assert!((a - b).abs() < 1e-5, "{a} became {b}");
        }
        start += ring.len();
    }
    assert!(rings > 100, "{rings}");
}

/// Long hair of a figure that looks aside, as rings in millimetres.
fn aside(asset: &SculptedCharacterAsset, yaw: f32) -> (Arc<Tress>, Vec<Vec<[Vec3; locks::RING]>>) {
    let mut p = designed(HairDesign {
        back: Back::Long,
        ..HairDesign::default()
    });
    p.head_yaw_deg = yaw;
    let tress = asset.tress(&p).unwrap();
    let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
    let mesh = &hair(&ch).unwrap().vertices;
    let rings = rings_of(&tress, |i| mesh[i].pos * 1000.0);
    (tress, rings)
}

#[test]
fn upper_locks_lie_on_the_lower_ones_behind_a_turned_head() {
    for (name, yaw) in [("female", 34.0), ("female", -34.0), ("male", 34.0)] {
        let (tress, rings) = aside(asset(name), yaw);
        let layer = |i: usize| (tress.guides[i].zone == Zone::Back).then(|| tress.guides[i].layer);
        let (mut seen, mut sunk) = (0, 0);
        for (i, lock) in rings.iter().enumerate() {
            let Some(own) = layer(i) else { continue };
            // The line in the middle of the outside, where it lies on the back.
            let free = &lock[lock.len() / 2..];
            for p in free.iter().map(|ring| ring[3]).filter(|p| p.x.abs() < 70.0) {
                let below = (0..rings.len()).filter(|&k| layer(k).is_some_and(|l| l < own));
                let deep = below.map(|k| cover_from(&rings[k], p, Vec3::NEG_Z));
                seen += 1;
                sunk += usize::from(deep.fold(0.0, f32::max) > 1.0);
            }
        }
        assert!(
            seen > 100 && sunk * 50 < seen,
            "{name} {yaw}: {sunk} of {seen}"
        );
    }
}

#[test]
fn locks_lie_flat_on_the_back_when_the_head_turns() {
    // How far the locks behind the back stand on their edge, degrees.
    let lean = |yaw: f32| {
        let (tress, rings) = aside(asset("female"), yaw);
        let back = rings
            .iter()
            .zip(&tress.guides)
            .filter(|(_, g)| g.zone == Zone::Back);
        let mut all = Vec::new();
        for ring in back.flat_map(|(lock, _)| &lock[lock.len() / 2..]) {
            let (a, b) = (ring[0], ring[locks::RING / 2]);
            if a.distance(b) > 30.0 && (a.x + b.x).abs() < 140.0 {
                all.push(((a.z - b.z) / (a.x - b.x)).atan().to_degrees().abs());
            }
        }
        assert!(all.len() > 20, "{} sections", all.len());
        all.iter().sum::<f32>() / all.len() as f32
    };
    assert!(lean(0.0) < 10.0, "{}", lean(0.0));
    for yaw in [34.0, -34.0] {
        assert!(lean(yaw) < 18.5, "{yaw}: {}", lean(yaw));
    }
}

#[test]
fn hair_that_stays_behind_a_turn_faces_away_from_the_head() {
    const TURN: f32 = 0.45;
    let asset = asset("female");
    for back in [Back::Bob, Back::Layers, Back::Long] {
        let tress = asset.tress(&designed(HairDesign {
            back,
            ..HairDesign::default()
        }));
        let tress = tress.unwrap();
        // The ends swing around the head, the roots stay with it.
        let middle = tress.skull.centre;
        let swung = |g: &Guide| -> HairChain {
            std::array::from_fn(|i| {
                let share = (i as f32 / 2.0).min(1.0);
                let turn = Quat::from_rotation_y(TURN * share);
                middle + turn * (g.rest[i] - middle) - g.rest[i]
            })
        };
        let offsets: Vec<_> = tress.guides.iter().map(swung).collect();
        let mut moved: Vec<_> = tress.vertices.iter().map(|v| v.pos).collect();
        bend(&mut moved, &tress, &offsets);
        let (still, moved) = (locks_of(&tress), rings_of(&tress, |i| moved[i]));
        let mut sections = 0;
        for (i, g) in tress.guides.iter().enumerate() {
            if g.zone != Zone::Back {
                continue;
            }
            let free = still[i].len() * 4 / 5;
            for (a, b) in still[i][free..].iter().zip(&moved[i][free..]) {
                // Where a lock ends in a point it has no width to speak of.
                let [a, b] = [a, b].map(|r| (r[0] - r[locks::RING / 2]).with_y(0.0));
                if a.length() > 8.0 {
                    sections += 1;
                    let turn = a.angle_between(b);
                    // A wide lock takes a while to follow.
                    let whole = 0.6 * TURN..1.2 * TURN;
                    assert!(whole.contains(&turn), "{back:?} {i}: {turn}");
                }
            }
        }
        assert!(sections > 20, "{back:?}: {sections}");
    }
}

#[test]
fn hair_hangs_down_when_the_head_nods_or_tilts() {
    let asset = asset("female");
    let mut p = designed(HairDesign {
        back: Back::Ponytail,
        sides: Sides::Locks,
        temples: 0.5,
        length: 0.6,
        ..HairDesign::default()
    });
    p.head_roll_deg = 18.0;
    let locks = asset.coiffure(&p).unwrap();
    let scene = locks.scene(asset, &p);
    for g in locks.guides().iter().filter(|g| g.zone == Zone::Temple) {
        if g.length() < 0.12 {
            continue;
        }
        let chain = scene.hang(g);
        let end = chain[NODES - 1] - chain[NODES - 2];
        let rest = g.rest[NODES - 1] - g.rest[NODES - 2];
        // Rigid hair would follow the tilt of eighteen degrees.
        let lean = |v: Vec3| v.x.atan2(-v.y).to_degrees();
        assert!((lean(end) - lean(rest)).abs() < 14.0, "{end} {rest}");
        for (now, rest) in chain.windows(2).zip(g.rest.windows(2)) {
            let long = ((rest[1] - rest[0]) * scene.head.scale).length();
            assert!((now[0].distance(now[1]) - long).abs() < 1e-5);
        }
    }
}

#[test]
fn hair_lies_on_the_body_in_every_pose_of_head_and_arms() {
    let female = asset("female");
    let looks = [
        (Back::Long, Sides::Locks, 0.7),
        (Back::Layers, Sides::Hime, 0.4),
        (Back::TwinTails, Sides::Locks, 0.3),
    ];
    for (back, sides, temples) in looks {
        let hair = HairDesign {
            back,
            sides,
            temples,
            length: 0.7,
            ..HairDesign::default()
        };
        for (yaw, pitch, roll, shoulder, bust) in [
            (0.0, 0.0, 0.0, 0.0, 0.0),
            (38.0, 0.0, 0.0, 0.0, 0.9),
            (-38.0, 20.0, 10.0, 60.0, 0.0),
            (0.0, -26.0, 0.0, -40.0, 0.4),
            (0.0, 26.0, -18.0, 0.0, 0.0),
        ] {
            let mut p = designed(hair);
            (p.head_yaw_deg, p.head_pitch_deg, p.head_roll_deg) = (yaw, pitch, roll);
            p.action.shoulder = [shoulder, -shoulder];
            p.bust_size = bust;
            let ch = deform_sculpted_character(female, &p, MeshDetailLevel::Draft);
            let (deep, at) = ch.hair_overlap();
            assert!(
                deep < 0.001,
                "{back:?} {yaw} {pitch} {roll} {shoulder}: {deep} at {at}"
            );
        }
    }
}

#[test]
fn ready_haircuts_differ_and_keep_whatever_colours_they_get() {
    for (i, kind) in Haircut::ALL.into_iter().enumerate() {
        let cut = HairDesign::haircut(kind);
        assert_eq!(cut.shape().values(), {
            // Ready cuts bring no colours of their own.
            let mut plain = cut.values();
            plain[13..17].fill(0.0);
            plain
        });
        let dyed = HairDesign {
            tip_color: [0.1, 0.2, 0.3],
            fade: 0.4,
            streaks: 0.5,
            ..cut
        };
        for (j, other) in Haircut::ALL.into_iter().enumerate() {
            let other = HairDesign::haircut(other);
            assert_eq!(dyed.cut_like(&other), i == j, "{kind:?}");
        }
    }
}

#[test]
fn a_lock_that_lands_on_its_edge_turns_over_and_keeps_its_width() {
    // Ten sections along x, 24 mm wide and 6 mm thick. They stand on edge,
    // and only the last three reach the ground.
    let (s, c) = 65_f32.to_radians().sin_cos();
    let (wide, thin) = (Vec3::new(0.0, s, c) * 0.012, Vec3::new(0.0, -c, s) * 0.003);
    let sections = (0..10).map(|i| {
        let centre = Vec3::new(0.01 * i as f32, if i < 7 { 0.020 } else { 0.004 }, 0.0);
        std::array::from_fn(|j| {
            let (s, c) = (TAU * j as f32 / locks::RING as f32).sin_cos();
            centre + wide * c + thin * s
        })
    });
    let before: Vec<[Vec3; locks::RING]> = sections.collect();
    let mut lock = before.clone();
    land(&mut lock, |p| p.with_y(p.y.max(0.0)));
    let width = |ring: &[Vec3; locks::RING]| ring[0].distance(ring[locks::RING / 2]);
    let slope = |ring: &[Vec3; locks::RING]| (ring[0].y - ring[6].y) / width(ring);
    for (i, ring) in lock.iter().enumerate() {
        assert!(ring.iter().all(|p| p.y >= 0.0), "{i} is under the ground");
        assert!(width(ring) > 0.97 * 0.024, "{i}: {} m wide", width(ring));
    }
    // It turns more than it climbs.
    let top = |ring: &[Vec3; locks::RING]| ring.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    assert!(top(&lock[9]) < top(&before[9]) + 0.002);
    // It turns on the way down and not at once where it lands.
    let slopes: Vec<f32> = lock.iter().map(slope).collect();
    assert!(slopes[7] < 0.75 && slopes[6] < 0.85, "{slopes:?}");
    assert!(
        slopes[..8].windows(2).all(|w| w[1] < w[0] + 1e-3),
        "{slopes:?}"
    );
    // Hair in the air stays as it is.
    let mut free = before[..7].to_vec();
    land(&mut free, |p| p.with_y(p.y.max(0.0)));
    assert_eq!(free, before[..7]);
}

/// Edges of wide locks used to sink into the shoulders, from where every
/// point of them came out on its own.
#[test]
fn wide_locks_lie_flat_on_the_back() {
    for (name, _, look) in heads() {
        let asset = asset(name);
        for kind in Haircut::ALL {
            let mut p = look.clone();
            p.hair = HairDesign::haircut(kind);
            let tress = asset.tress(&p).unwrap();
            let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
            let mesh = hair(&ch).unwrap();
            // Locks follow the layer that covers the scalp.
            let start = tress.vertices.iter().position(|v| v.aux[0] >= 1.0);
            let start = start.unwrap();
            let rings = mesh.vertices[start..]
                .chunks_exact(locks::RING)
                .zip(tress.vertices[start..].chunks_exact(locks::RING))
                .filter(|(_, rest)| {
                    let guide = rest[0].aux[0] as usize;
                    rest.iter().all(|v| v.aux[0] == rest[0].aux[0])
                        && guide > 0
                        && tress.guides[guide - 1].zone == Zone::Back
                });
            for (now, rest) in rings {
                let half = locks::RING / 2;
                let was = rest[0].pos.distance(rest[half].pos);
                let is = now[0].pos.distance(now[half].pos);
                assert!(
                    was < 0.020 || is > 0.75 * was,
                    "{name} {kind:?}: a lock {:.0} mm wide has {:.0} mm left at {}",
                    was * 1e3,
                    is * 1e3,
                    now[0].pos
                );
            }
        }
    }
}

#[test]
fn only_the_atlas_carries_the_colour_of_the_hair() {
    let asset = asset("female");
    let shades = |p: &CausalDeformParams| -> Vec<[f32; 4]> {
        let ch = deform_sculpted_character(asset, p, MeshDetailLevel::Draft);
        let hair = hair(&ch).unwrap();
        hair.vertices.iter().map(|v| v.color).collect()
    };
    let mut p = designed(HairDesign::default());
    let (dark, atlas) = (shades(&p), couture::Atlas::render(&p, 256));
    // A colour in the vertices would dye the painted locks a second time.
    let grey = |&[r, g, b, _]: &[f32; 4]| r == g && g == b && (0.6..1.4).contains(&r);
    assert!(dark.iter().all(grey));
    p.hair_color_linear = [0.60, 0.10, 0.02, 1.0];
    assert!(dark == shades(&p));
    assert_ne!(atlas, couture::Atlas::render(&p, 256));
}
