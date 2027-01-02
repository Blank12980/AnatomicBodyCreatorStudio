//! Avatars for programs that follow a person: the T-pose, the way back from
//! it, and what swings on the body.
use super::super::super::couture::closet::Outfit;
use super::super::super::couture::tests::asset;
use super::super::super::couture::Scheme;
use super::super::super::hair::{Back, HairDesign};
use super::super::super::{underwear, EvaluatedVertex, LimbState};
use super::super::tests::assert_sound;
use super::super::{FigureMesh, Finish};
use super::*;
use studio_math::closest_point_on_segment;

const DETAIL: MeshDetailLevel = MeshDetailLevel::Draft;

fn dressed(outfit: Outfit) -> CausalDeformParams {
    let mut p = CausalDeformParams {
        hair_style: 0,
        ..Default::default()
    };
    p.design.adult = true;
    p.choose_closet(outfit);
    p
}

fn peony() -> CausalDeformParams {
    CausalDeformParams::illustrated(Scheme::Peony)
}

/// A figure whose joints have turned about their heads, in the way every
/// engine blends them.
struct Posed<'a> {
    figure: &'a Figure,
    turns: Vec<Quat>,
    heads: Vec<Vec3>,
}

impl<'a> Posed<'a> {
    /// `own` is the turn of a joint against its parent.
    fn new(figure: &'a Figure, own: impl Fn(&str) -> Quat) -> Self {
        let (mut turns, mut heads) = (Vec::new(), Vec::new());
        for joint in &figure.joints {
            let (turn, head) = joint.parent.map_or((Quat::IDENTITY, joint.head), |p| {
                let way = joint.head - figure.joints[p].head;
                (turns[p], heads[p] + turns[p] * way)
            });
            turns.push(turn * own(&joint.name));
            heads.push(head);
        }
        Self {
            figure,
            turns,
            heads,
        }
    }

    fn at(&self, joint: usize, from: Vec3) -> Vec3 {
        self.heads[joint] + self.turns[joint] * from
    }

    fn point(&self, m: &FigureMesh, i: usize) -> Vec3 {
        let parts = m.joints[i].iter().zip(m.weights[i]).map(|(&j, w)| {
            let j = usize::from(j);
            self.at(j, m.vertices[i].pos - self.figure.joints[j].head) * w
        });
        parts.sum()
    }

    fn normal(&self, m: &FigureMesh, i: usize) -> Vec3 {
        let parts = m.joints[i].iter().zip(m.weights[i]);
        let parts = parts.map(|(&j, w)| self.turns[usize::from(j)] * m.vertices[i].normal * w);
        parts.sum::<Vec3>().normalize()
    }

    fn points(&self, m: &FigureMesh) -> Vec<Vec3> {
        (0..m.vertices.len()).map(|i| self.point(m, i)).collect()
    }
}

fn turned(degrees: f32) -> Quat {
    Quat::from_rotation_x(degrees.to_radians())
}

/// A wide step: the left leg is behind with a bent knee, the right one ahead.
fn stride(name: &str, k: f32) -> Quat {
    match name {
        "UpperLeg.L" => turned(25.0 * k),
        "LowerLeg.L" => turned(30.0 * k),
        "UpperLeg.R" => turned(-25.0 * k),
        _ => Quat::IDENTITY,
    }
}

#[test]
fn an_avatar_stands_straight_in_the_t_pose_on_the_floor() {
    let mut man = dressed(Outfit::Street);
    // The pose of the stage must not reach the file.
    man.elbow_flex_deg = 70.0;
    man.torso_lean_deg = 12.0;
    man.head_yaw_deg = 30.0;
    for (sex, p) in [("female", peony()), ("male", man)] {
        let avatar = Avatar::build(asset(sex), &p, DETAIL);
        let figure = &avatar.figure;
        assert_sound(figure);
        let bone = |name: &str| {
            let found = avatar.bones.iter().find(|(n, _)| n == name);
            figure.joints[found.unwrap_or_else(|| panic!("no {name}")).1].head
        };
        let along = |a: &str, b: &str, way: Vec3, least: f32| {
            let is = (bone(b) - bone(a)).normalize();
            assert!(is.dot(way) > least, "{sex} {a} to {b} goes {is}");
        };
        for (side, out) in [("left", Vec3::X), ("right", Vec3::NEG_X)] {
            let own = |name: &str| format!("{side}{name}");
            let line = |a: &str, b: &str, way: Vec3| along(&own(a), &own(b), way, 0.9999);
            line("UpperArm", "LowerArm", out);
            line("LowerArm", "Hand", out);
            for digit in ["Index", "Middle", "Ring", "Little"] {
                let [first, second, third] =
                    ["Proximal", "Intermediate", "Distal"].map(|part| format!("{digit}{part}"));
                line(&first, &second, out);
                line(&second, &third, out);
            }
            let thumb = (out + Vec3::Z).normalize();
            line("ThumbMetacarpal", "ThumbProximal", thumb);
            line("ThumbProximal", "ThumbDistal", thumb);
            // The back of the hand is up, so the index finger is in front.
            along(&own("LittleProximal"), &own("IndexProximal"), Vec3::Z, 0.94);
            line("UpperLeg", "LowerLeg", Vec3::NEG_Y);
            line("LowerLeg", "Foot", Vec3::NEG_Y);
            let foot = bone(&own("Toes")) - bone(&own("Foot"));
            assert!(foot.x.abs() < 1e-3 && foot.z > 0.05, "{sex} foot {foot}");
        }
        let heights = figure.meshes.iter().flat_map(|m| &m.vertices);
        let sole = heights.map(|v| v.pos.y).fold(f32::MAX, f32::min);
        assert!(sole.abs() < 1e-5, "{sex} stands at {sole}");
        assert!(avatar.eyes.y > 0.0 && avatar.eyes.z > 0.0 && avatar.eyes.x.abs() < 1e-3);
    }
}

#[test]
fn lowered_arms_bring_back_the_shape_of_the_studio() {
    let asset = asset("female");
    let (figure, tips) = Figure::compose(asset, &peony().at_ease(), DETAIL);
    let stretch = Stretch::new(&figure.joints, &tips, &Names::new(&figure.joints));
    let mut wide = figure.clone();
    stretch.apply(&mut wide);
    let back = Posed {
        figure: &wide,
        turns: stretch.turns.iter().map(|q| q.inverse()).collect(),
        heads: figure.joints.iter().map(|j| j.head).collect(),
    };
    let mut farthest = 0.0f32;
    for (was, now) in figure.meshes.iter().zip(&wide.meshes) {
        let points = was.vertices.iter().zip(&now.vertices).zip(back.points(now));
        for ((a, b), again) in points {
            assert!(a.pos.distance(again) < 5e-5, "{} at {}", was.name, a.pos);
            farthest = farthest.max(a.pos.distance(b.pos));
        }
    }
    assert!(farthest > 0.3, "the arms have moved by {farthest}");
}

/// Everything beside the lines and the eyes gets an outline from a shell that
/// is turned inside out. A surface with the wrong side ahead would be black.
#[test]
fn every_surface_with_an_outline_faces_outwards() {
    let mut cozy = dressed(Outfit::Cozy);
    cozy.hair_style = CausalDeformParams::DESIGNED_HAIR;
    let female = asset("female");
    let figures = [
        ("peony", &female, peony()),
        ("camellia", &female, CausalDeformParams::camellia()),
        ("cozy", &female, cozy),
        ("smart", &asset("male"), dressed(Outfit::Smart)),
    ];
    for (who, asset, p) in figures {
        let figure = Figure::compose(asset, &p.at_ease(), DETAIL).0;
        let outlined = |m: &&FigureMesh| {
            matches!(
                m.finish,
                Finish::Skin | Finish::Painted | Finish::Eye(_) | Finish::Dyed(_)
            )
        };
        for m in figure.meshes.iter().filter(outlined) {
            let (mut right, mut all) = (0.0, 0.0);
            for t in m.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| &m.vertices[t[k] as usize]);
                let way = (b.pos - a.pos).cross(c.pos - a.pos);
                all += way.length();
                if way.dot(a.normal + b.normal + c.normal) > 0.0 {
                    right += way.length();
                }
            }
            assert!(right > 0.97 * all, "{who} {} {}", m.name, right / all);
        }
    }
}

/// Share of a window around a drawn eye where the outline lies over the face,
/// seen from the front or with the head turned. The outline is a shell a
/// little outside the skin that only shows its inner side.
fn outline_over_eye(figure: &Figure, eye: Vec3, yaw: f32) -> f32 {
    const WIDE: usize = 130;
    const TALL: usize = 76;
    const STEP: f32 = 0.0005;
    let turn = Quat::from_rotation_y(yaw.to_radians());
    let origin = turn * eye - Vec3::new(WIDE as f32, 0.45 * TALL as f32, 0.0) * 0.5 * STEP;
    let mut depth = [vec![f32::MIN; WIDE * TALL], vec![f32::MIN; WIDE * TALL]];
    let mut draw = |map: usize, p: [Vec3; 3]| {
        let [a, b, c] = p.map(|p| (turn * p - origin) / STEP);
        let area = (b - a).truncate().perp_dot((c - a).truncate());
        let front = area > 0.0;
        if area.abs() < 1e-6 || front == (map == 1) {
            return;
        }
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        let range = |lo: f32, hi: f32, n: usize| {
            (lo.ceil().max(0.0) as usize)..((hi.floor() + 1.0).clamp(0.0, n as f32) as usize)
        };
        for y in range(lo.y, hi.y, TALL) {
            for x in range(lo.x, hi.x, WIDE) {
                let p = Vec2::new(x as f32, y as f32);
                let to = [a, b, c].map(|q| q.truncate() - p);
                let u = to[1].perp_dot(to[2]) / area;
                let v = to[2].perp_dot(to[0]) / area;
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 {
                    let z = a.z * u + b.z * v + c.z * (1.0 - u - v);
                    let slot = &mut depth[map][y * WIDE + x];
                    *slot = slot.max(z * STEP);
                }
            }
        }
    };
    for m in &figure.meshes {
        for t in m.indices.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| &m.vertices[t[k] as usize]);
            if v[0].pos.distance(eye) > 0.08 {
                continue;
            }
            draw(0, v.map(|v| v.pos));
            if !m.finish.is_skin() {
                // Lines and eyes are seen from both sides.
                draw(0, [v[0].pos, v[2].pos, v[1].pos]);
            }
            if m.finish == Finish::Skin {
                draw(1, v.map(|v| v.pos + v.normal * 0.00055));
            }
        }
    }
    let [face, shell] = &depth;
    let over = face.iter().zip(shell).filter(|(f, s)| *s > *f);
    over.count() as f32 / (WIDE * TALL) as f32
}

#[test]
fn the_outline_of_a_face_stays_below_its_drawn_eyes() {
    let plain = CausalDeformParams {
        hair_style: 0,
        ..CausalDeformParams::default()
    };
    let mut adult = plain.clone();
    adult.design.adult = true;
    let mut mira = CausalDeformParams::mira();
    mira.hair_style = 0;
    let mut doll = peony();
    doll.hair_style = 0;
    let faces = [
        ("woman", asset("female"), adult.clone()),
        ("man", asset("male"), adult),
        ("mira", asset("female"), mira),
        ("doll", asset("female"), doll),
    ];
    for (who, asset, p) in faces {
        let figure = Figure::compose(asset, &p.at_ease(), DETAIL).0;
        for side in [1.0f32, -1.0] {
            let eyes = figure
                .meshes
                .iter()
                .filter(|m| matches!(m.finish, Finish::Eye(_)));
            let points = eyes.flat_map(|m| &m.vertices).map(|v| v.pos);
            let own = points.filter(|p| p.x * side > 0.0);
            let (sum, count) = own.fold((Vec3::ZERO, 0.0f32), |(s, n), p| (s + p, n + 1.0));
            for yaw in [0.0, -12.0, -28.0] {
                let share = outline_over_eye(&figure, sum / count, side * yaw);
                assert!(share < 1e-3, "{who} {side} {yaw}: {share}");
            }
        }
        // Everything else keeps its line, the ridge of the nose above all.
        let count = |finish: Finish| {
            let own = figure.meshes.iter().filter(|m| m.finish == finish);
            own.map(|m| m.indices.len()).sum::<usize>()
        };
        assert!(count(Finish::Fold) * 25 < count(Finish::Skin), "{who}");
        let head = figure.joints.iter().find(|j| j.name == "Head").unwrap();
        let folds = figure.meshes.iter().filter(|m| m.finish == Finish::Fold);
        let mut folds = folds.flat_map(|m| &m.vertices);
        assert!(
            folds.all(|v| (v.pos.x - head.head.x).abs() > 0.003),
            "{who}"
        );
    }
}

#[test]
fn lost_limbs_leave_nothing_on_their_joints_and_no_torn_surface() {
    use LimbState::{Absent, Full, Stump};
    let asset = asset("female");
    let mut p = dressed(Outfit::Street);
    p.hair_style = CausalDeformParams::DESIGNED_HAIR;
    p.hair.back = Back::Long;
    let whole = Avatar::build(asset, &p, DETAIL);
    for limbs in [
        [Stump, Full, Full, Stump],
        [Full, Absent, Absent, Full],
        [Absent, Stump, Stump, Absent],
    ] {
        p.limb_presence = limbs;
        let avatar = Avatar::build(asset, &p, DETAIL);
        let figure = &avatar.figure;
        assert_sound(figure);
        let gone = || asset.ends(limbs).flat_map(|(_, end)| &end.gone);
        assert!(gone().count() > 20);
        for m in &figure.meshes {
            for (joints, weights) in m.joints.iter().zip(&m.weights) {
                let mut held = joints.iter().zip(weights).filter(|(_, w)| **w > 0.0);
                let lost = held.find(|(j, _)| gone().any(|g| *g == usize::from(**j)));
                let name = |j: u16| &figure.joints[usize::from(j)].name;
                assert!(
                    lost.is_none(),
                    "{} on {:?}",
                    m.name,
                    lost.map(|l| name(*l.0))
                );
            }
            for v in &m.vertices {
                assert!(v.pos.is_finite() && v.normal.is_normalized(), "{}", m.name);
            }
            // Skin beyond the cut is folded up, which a file does not need.
            let is_flat = |t: &[u32]| {
                let [a, b, c] = [0, 1, 2].map(|k| m.vertices[t[k] as usize].pos);
                a == b || b == c || c == a
            };
            assert!(
                !m.indices.chunks_exact(3).any(is_flat),
                "{} is folded",
                m.name
            );
        }
        let triangles = |a: &Avatar| {
            a.figure
                .meshes
                .iter()
                .map(|m| m.indices.len())
                .sum::<usize>()
        };
        assert!(triangles(&avatar) < triangles(&whole));
        // Every program asks for all the bones of a person.
        assert_eq!(avatar.bones, whole.bones);
        for c in &avatar.colliders {
            let numbers = c.ends.iter().all(|e| e.is_finite()) && c.radius.is_finite();
            assert!(numbers && c.radius < 0.25, "{c:?}");
            assert!(
                !gone().any(|g| *g == c.joint),
                "{} holds on to nothing",
                c.name
            );
        }
        assert!(!avatar.springs.is_empty());
    }
}

fn gap(c: &Collider, at: impl Fn(usize, Vec3) -> Vec3, point: Vec3, radius: f32) -> f32 {
    let ends = c.ends.map(|end| at(c.joint, end));
    point.distance(closest_point_on_segment(point, ends[0], ends[1])) - c.radius - radius
}

#[test]
fn springs_hang_in_order_and_touch_nothing_at_rest() {
    let asset = asset("female");
    let mut cozy = dressed(Outfit::Cozy);
    cozy.hair_style = CausalDeformParams::DESIGNED_HAIR;
    cozy.hair = HairDesign {
        back: Back::Long,
        ..Default::default()
    };
    let looks = [
        ("peony", peony(), Some(("Tail_", 5))),
        (
            "camellia",
            CausalDeformParams::camellia(),
            Some(("Skirt_", 10)),
        ),
        ("cozy", cozy, Some(("Skirt_", 8))),
        ("casual", dressed(Outfit::Casual), None),
    ];
    for (who, p, cloth) in looks {
        let avatar = Avatar::build(asset, &p, DETAIL);
        let joints = &avatar.figure.joints;
        let at = |joint: usize, from: Vec3| joints[joint].head + from;
        let mut used = vec![false; joints.len()];
        let mut names = std::collections::BTreeSet::new();
        for spring in &avatar.springs {
            assert!(names.insert(&spring.name), "{who} has two {}", spring.name);
            assert!(spring.links.len() > 1);
            for link in &spring.links {
                assert!(joints[link.joint].loose);
                assert!(!std::mem::replace(&mut used[link.joint], true));
                let numbers = [link.radius, link.stiffness, link.gravity, link.drag];
                assert!(numbers.iter().all(|n| *n > 0.0 && n.is_finite()));
                assert!(link.drag <= 1.0);
            }
            for pair in spring.links.windows(2) {
                assert_eq!(joints[pair[1].joint].parent, Some(pair[0].joint));
                for &c in &spring.colliders {
                    let c = &avatar.colliders[c];
                    let tail = joints[pair[1].joint].head;
                    let gap = gap(c, at, tail, pair[0].radius);
                    assert!(gap > -1e-4, "{who} {} in {} by {gap}", spring.name, c.name);
                }
            }
            // The boards beside the legs are for cloth alone.
            let boards = spring.colliders.iter();
            let boards = boards.filter(|&&c| avatar.colliders[c].name == "Beside");
            let hangs = cloth.is_some_and(|(name, _)| spring.name.starts_with(name));
            assert_eq!(boards.count() > 10, hangs, "{who} {}", spring.name);
        }
        let hung = |(name, _): (&str, usize)| {
            let own = avatar.springs.iter().filter(|s| s.name.starts_with(name));
            own.count()
        };
        assert_eq!(cloth.map(hung), cloth.map(|c| c.1), "{who}");
        assert!(joints.iter().zip(&used).all(|(j, used)| j.loose == *used));
        for c in &avatar.colliders {
            assert!(
                (0.01..0.25).contains(&c.radius),
                "{who} {} {}",
                c.name,
                c.radius
            );
            assert!(!joints[c.joint].loose);
        }
        assert_eq!(avatar.rolls.len(), 2);
        for roll in &avatar.rolls {
            assert!((0.0..1.0).contains(&roll.share) && roll.share > 0.0);
            // The hand and the joint in the forearm hang on the same elbow.
            assert_eq!(joints[roll.source].parent, joints[roll.joint].parent);
        }
    }
}

/// The way of a chain in one frame, as VRM 1.0 describes it.
struct Swing<'a> {
    avatar: &'a Avatar,
    /// Ends of the links now and one frame ago.
    tails: Vec<Vec<[Vec3; 2]>>,
}

impl<'a> Swing<'a> {
    fn new(avatar: &'a Avatar) -> Self {
        let joints = &avatar.figure.joints;
        let tails = avatar.springs.iter().map(|s| {
            let ends = s.links.windows(2).map(|w| [joints[w[1].joint].head; 2]);
            ends.collect()
        });
        Self {
            avatar,
            tails: tails.collect(),
        }
    }

    fn step(&mut self, body: &Posed, dt: f32) {
        let joints = &self.avatar.figure.joints;
        for (spring, tails) in self.avatar.springs.iter().zip(&mut self.tails) {
            let root = spring.links[0].joint;
            let parent = joints[root].parent.unwrap();
            let mut turn = body.turns[parent];
            let mut head = body.at(parent, joints[root].head - joints[parent].head);
            for (pair, tail) in spring.links.windows(2).zip(tails) {
                let (link, next) = (pair[0], pair[1].joint);
                let bone = joints[next].head - joints[link.joint].head;
                let keep = |p: Vec3| head + (p - head).normalize() * bone.length();
                let mut to = tail[0]
                    + (tail[0] - tail[1]) * (1.0 - link.drag)
                    + turn * bone.normalize() * link.stiffness * dt
                    + Vec3::NEG_Y * link.gravity * dt;
                to = keep(to);
                for &c in &spring.colliders {
                    let c = &self.avatar.colliders[c];
                    let ends = c.ends.map(|end| body.at(c.joint, end));
                    let near = closest_point_on_segment(to, ends[0], ends[1]);
                    let deep = c.radius + link.radius - to.distance(near);
                    if deep > 0.0 {
                        to = keep(to + (to - near).normalize() * deep);
                    }
                }
                *tail = [to, tail[0]];
                let way = (turn.inverse() * (to - head)).normalize();
                turn *= Quat::from_rotation_arc(bone.normalize(), way);
                head = to;
            }
        }
    }
}

#[test]
fn a_leg_behind_carries_the_coat_along_instead_of_stepping_through_it() {
    let avatar = Avatar::build(asset("female"), &peony(), DETAIL);
    let figure = &avatar.figure;
    let mut swing = Swing::new(&avatar);
    let rest = swing.tails.clone();
    let body = |k: f32| Posed::new(figure, |name| stride(name, k));
    for _ in 0..30 {
        swing.step(&body(0.0), 1.0 / 60.0);
    }
    for (spring, (was, now)) in avatar.springs.iter().zip(rest.iter().zip(&swing.tails)) {
        // Hair sags a little, cloth keeps its cut.
        let most = if spring.name.starts_with("Tail_") {
            0.02
        } else {
            0.05
        };
        for (was, now) in was.iter().zip(now) {
            let moved = was[0].distance(now[0]);
            assert!(moved < most, "{} drifts by {moved} at rest", spring.name);
        }
    }
    for frame in 0..80 {
        let t = (frame as f32 / 40.0).min(1.0);
        swing.step(&body(t * t * (3.0 - 2.0 * t)), 1.0 / 60.0);
    }
    let last = body(1.0);
    let joint = |name: &str| figure.joints.iter().position(|j| j.name == name).unwrap();
    let [knee, ankle] = ["LowerLeg.L", "Foot.L"].map(|name| last.heads[joint(name)]);
    let mut lifted = 0;
    for (spring, tails) in avatar.springs.iter().zip(&swing.tails) {
        // The three lines that hang behind the left leg and the middle.
        if !["Tail_2", "Tail_3"].contains(&spring.name.as_str()) {
            continue;
        }
        for [tail, _] in tails.iter().filter(|t| t[0].y < knee.y) {
            let share = (knee.y - tail.y) / (knee.y - ankle.y);
            let shin = knee.lerp(ankle, share);
            assert!(tail.z < shin.z - 0.02, "{} {tail} {shin}", spring.name);
            lifted += 1;
        }
    }
    assert!(lifted >= 2, "only {lifted} links reach below the knee");
}

/// A cape that kept to the trunk sank into the heads of the sleeves as soon as
/// the arms went up.
#[test]
fn a_cape_stays_over_the_sleeves_of_raised_arms() {
    let female = asset("female");
    for (who, p) in [("Peony", peony()), ("Astra", CausalDeformParams::astra())] {
        let avatar = Avatar::build(female, &p, DETAIL);
        let figure = &avatar.figure;
        let arms = |degrees: f32| {
            Posed::new(figure, |name| match name {
                "UpperArm.L" => Quat::from_rotation_z(degrees.to_radians()),
                "UpperArm.R" => Quat::from_rotation_z(-degrees.to_radians()),
                _ => Quat::IDENTITY,
            })
        };
        let named = |name: &'static str| figure.meshes.iter().filter(move |m| m.name == name);
        let height = figure
            .joints
            .iter()
            .find(|j| j.name == "UpperArm.L")
            .unwrap()
            .head
            .y;
        for sleeve in ["Sleeve.L", "Sleeve.R"] {
            // Every place of the cape and the one of the sleeve right below.
            let lowered = arms(-68.0);
            let below: Vec<_> = named(sleeve)
                .flat_map(|m| {
                    let all = lowered.points(m).into_iter().enumerate();
                    all.map(move |(i, at)| (m, i, at))
                })
                .filter(|(_, _, at)| at.y > height - 0.03)
                .collect();
            let mut pairs = Vec::new();
            for m in named("Jacket") {
                let places = lowered.points(m).into_iter().enumerate();
                for (i, at) in places.filter(|(_, at)| at.y > height - 0.01) {
                    let far = |b: &&(&FigureMesh, usize, Vec3)| b.2.distance_squared(at);
                    let near = below
                        .iter()
                        .min_by(|a, b| far(a).total_cmp(&far(b)))
                        .unwrap();
                    let above = (at - near.2).dot(lowered.normal(near.0, near.1));
                    if near.2.distance(at) < 0.015 && above > 0.001 {
                        pairs.push((m, i, near.0, near.1));
                    }
                }
            }
            assert!(pairs.len() > 50, "{who} {sleeve}: {} places", pairs.len());
            for raised in [-35.0, 0.0, 30.0] {
                let posed = arms(raised);
                let sunk = |&&(m, i, below, k): &&(&FigureMesh, usize, &FigureMesh, usize)| {
                    let [cape, cloth] = [posed.point(m, i), posed.point(below, k)];
                    (cape - cloth).dot(posed.normal(below, k)) < -0.003
                };
                let sunk = pairs.iter().filter(sunk).count();
                assert!(
                    sunk * 50 < pairs.len(),
                    "{who} {sleeve} at {raised}: {sunk} of {} places are inside",
                    pairs.len()
                );
            }
        }
        // What the jacket hides for good is not in the file.
        let skin = |m: &&FigureMesh| m.finish == Finish::Skin || m.name == underwear::BASE;
        let left = figure.meshes.iter().filter(skin).flat_map(|m| &m.vertices);
        let chest = |v: &&EvaluatedVertex| {
            v.pos.x.abs() < 0.25 && (height - 0.15..height - 0.03).contains(&v.pos.y)
        };
        assert_eq!(left.filter(chest).count(), 0, "{who}");
    }
}

/// Longest way that an edge grows by in a wide step.
fn torn(avatar: &Avatar) -> (f32, String, Vec3) {
    let posed = Posed::new(&avatar.figure, |name| stride(name, 1.0));
    let mut worst = (0.0, String::new(), Vec3::ZERO);
    let worn = |m: &&FigureMesh| {
        !m.name.starts_with("Drawn") && matches!(m.finish, Finish::Painted | Finish::Dyed(_))
    };
    for m in avatar.figure.meshes.iter().filter(worn) {
        let points = posed.points(m);
        for t in m.indices.chunks_exact(3) {
            for (a, b) in [(0, 1), (1, 2), (2, 0)].map(|(i, j)| (t[i] as usize, t[j] as usize)) {
                let long = m.vertices[a].pos.distance(m.vertices[b].pos);
                let grown = points[a].distance(points[b]) - long;
                if grown > worst.0 {
                    worst = (grown, m.name.clone(), m.vertices[a].pos);
                }
            }
        }
    }
    worst
}

#[test]
fn a_wide_step_does_not_tear_the_clothes() {
    let female = asset("female");
    let outfits = Outfit::ALL.iter();
    let mut looks: Vec<_> = outfits.map(|&o| (format!("{o:?}"), dressed(o))).collect();
    looks.push(("Peony".to_owned(), peony()));
    looks.push(("Camellia".to_owned(), CausalDeformParams::camellia()));
    for (who, p) in looks {
        let (grown, name, at) = torn(&Avatar::build(female, &p, DETAIL));
        assert!(grown < 0.03, "{who}: {name} grows by {grown} at {at}");
    }
}

#[test]
fn drawn_eyes_follow_the_look_on_their_pictures_and_modelled_ones_turn() {
    let asset = asset("female");
    let avatar = Avatar::build(asset, &peony(), DETAIL);
    let Gaze::Picture { left, up } = avatar.gaze else {
        panic!("drawn eyes have pictures");
    };
    assert!(avatar.bones.iter().all(|(name, _)| !name.ends_with("Eye")));
    for eye in [0, 1] {
        let own = |m: &&FigureMesh| m.finish == Finish::Eye(eye);
        let m = avatar.figure.meshes.iter().find(own).unwrap();
        // Where the middle of the picture lies on the face after a shift.
        let iris = |shift: Vec2| {
            let far = |i: &usize| (m.vertices[*i].uv + shift).distance(Vec2::splat(0.5));
            let all = 0..m.vertices.len();
            let best = all.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap();
            m.vertices[best].pos
        };
        let [rest, aside, above] = [Vec2::ZERO, left, up].map(iris);
        assert!(aside.x > rest.x + 0.002, "eye {eye}: {rest} to {aside}");
        assert!(above.y > rest.y + 0.001, "eye {eye}: {rest} to {above}");
        // Lids close over the eye, it does not shrink with them.
        for morph in m.morphs.iter().filter(|m| m.name.starts_with("blink")) {
            let far = morph.deltas.iter().map(|(_, d)| d.length());
            assert!(far.fold(0.0, f32::max) < 1e-3);
        }
    }

    let mut modelled = CausalDeformParams::astra();
    modelled.toggle_drawing(true);
    let avatar = Avatar::build(asset, &modelled, DETAIL);
    assert_eq!(avatar.gaze, Gaze::Joints);
    for name in ["leftEye", "rightEye"] {
        assert!(avatar.bones.iter().any(|(n, _)| n == name));
    }
}
