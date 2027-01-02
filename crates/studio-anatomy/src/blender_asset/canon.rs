//! Sculpture of the two mannequins below the jaw. The file supplies topology,
//! weights and a plain body. Forms are laid over it by anatomical address,
//! for example "a third down the shin, on the inner side", so both bodies
//! share one description. Broad forms move the control mesh once at load.
//! Narrow ones, from collar bones to knuckles, are finer than that mesh and
//! are added to the refined surface.
use super::{
    couture::solid::Solid, smoothstep01, BoneRole, CharacterGender, SculptedBone, SculptedSubmesh,
    Vec3,
};
use BoneRole::*;

/// What a form is made of decides which sliders change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tissue {
    /// Bones, and the tendons and pads of hands and feet. Training leaves
    /// them as they are.
    Bone,
    Muscle,
}
use Tissue::*;

/// A soft ridge or hollow along a short line on the skin. Millimetres.
#[derive(Clone, Copy, Debug)]
struct Form {
    from: Vec3,
    to: Vec3,
    /// Where the distance falls off to a third.
    reach: f32,
    rise: f32,
    /// Side of the body the form lies on.
    out: Vec3,
    tissue: Tissue,
}

impl Form {
    fn at(&self, p: Vec3, n: Vec3) -> f32 {
        let middle = (self.from + self.to) * 0.5;
        let span = (self.to - self.from).length() * 0.5;
        if p.distance_squared(middle) > (span + 2.4 * self.reach).powi(2) {
            return 0.0;
        }
        let line = self.to - self.from;
        let t = ((p - self.from).dot(line) / line.length_squared().max(1e-6)).clamp(0.0, 1.0);
        let d = p.distance(self.from + line * t) / self.reach;
        let facing = smoothstep01((n.dot(self.out) + 0.10) / 0.55);
        self.rise * facing * (-d * d).exp()
    }
}

/// Address on a limb: share of its length, and degrees from the front
/// towards the inner side.
type Place = (f32, f32);

pub(super) struct Limb {
    from: Vec3,
    axis: Vec3,
    length: f32,
    front: Vec3,
    inner: Vec3,
    /// Skin of the limb: share, degrees, distance from the bone.
    skin: Vec<(f32, f32, f32)>,
}

impl Limb {
    pub fn new(from: Vec3, to: Vec3, body: &[Vec3], owned: &[bool]) -> Self {
        let line = to - from;
        let length = line.length().max(1.0);
        let axis = line / length;
        let front = (Vec3::Z - axis * axis.z).normalize();
        let inner = axis.cross(front);
        let mut limb = Self {
            from,
            axis,
            length,
            front,
            inner,
            skin: Vec::new(),
        };
        for (p, _) in body.iter().zip(owned).filter(|(_, &own)| own) {
            let d = *p - from;
            let t = d.dot(axis) / length;
            if (-0.25..1.25).contains(&t) {
                let r = d - axis * d.dot(axis);
                let turn = r.dot(inner).atan2(r.dot(front)).to_degrees();
                limb.skin.push((t, turn, r.length()));
            }
        }
        limb
    }

    /// The same limb measured from a place that much further down.
    pub fn shortened(mut self, way: f32) -> Self {
        let length = self.length - way;
        for (t, ..) in &mut self.skin {
            *t = (*t * self.length - way) / length;
        }
        self.from += self.axis * way;
        self.length = length;
        self
    }

    pub fn way(&self, turn: f32) -> Vec3 {
        let (s, c) = turn.to_radians().sin_cos();
        self.front * c + self.inner * s
    }

    /// Distance of the skin from the bone at an address.
    pub fn radius(&self, (t, turn): Place) -> f32 {
        let (mut sum, mut total) = (0.0, 1e-6);
        for &(at, angle, r) in &self.skin {
            let around = (angle - turn + 540.0).rem_euclid(360.0) - 180.0;
            let w = (-((at - t) / 0.035).powi(2) - (around / 16.0).powi(2)).exp();
            sum += r * w;
            total += w;
        }
        sum / total
    }

    /// The skin at an address.
    pub fn find(&self, place: Place) -> Vec3 {
        let bone = self.from + self.axis * (place.0 * self.length);
        bone + self.way(place.1) * self.radius(place)
    }

    fn form(&self, a: Place, b: Place, reach: f32, rise: f32, tissue: Tissue) -> Form {
        Form {
            from: self.find(a),
            to: self.find(b),
            reach,
            rise,
            out: (self.way(a.1) + self.way(b.1)).normalize_or(self.front),
            tissue,
        }
    }
}

/// Heights of the female canon, matched to the joints of either body.
pub(super) struct Trunk {
    heights: Vec<(f32, f32)>,
    /// Breadth of the shoulders against that canon.
    pub wide: f32,
    pub body: Vec<Vec3>,
    normals: Vec<Vec3>,
    /// Skin of the trunk without the arms.
    pub owned: Vec<bool>,
}

impl Trunk {
    /// Height in this body.
    pub fn level(&self, y: f32) -> f32 {
        super::couture::visage::curve(&self.heights, y)
    }

    pub fn find(&self, x: f32, y: f32, back: bool) -> Vec3 {
        let at = Vec3::new(x * self.wide, self.level(y), 0.0);
        let side = if back { -1.0 } else { 1.0 };
        let (mut sum, mut total) = (0.0, 1e-9);
        for ((p, n), _) in self
            .body
            .iter()
            .zip(&self.normals)
            .zip(&self.owned)
            .filter(|(_, &own)| own)
        {
            if n.z * side > 0.15 && p.x > -4.0 {
                let d = (p.truncate() - at.truncate()).length() / 9.0;
                let w = (-d * d).exp();
                sum += p.z * w;
                total += w;
            }
        }
        at.with_z(sum / total)
    }

    /// The skin on top of the shoulder.
    pub fn top(&self, x: f32, z: f32) -> Vec3 {
        let x = x * self.wide;
        let (mut sum, mut total) = (0.0, 1e-9);
        let skin = self.body.iter().zip(&self.normals);
        for ((p, n), _) in skin.zip(&self.owned).filter(|(_, &own)| own) {
            if n.y > 0.10 && p.x > -4.0 && p.y > self.level(1290.0) && p.y < self.level(1450.0) {
                let d = Vec3::new(p.x - x, 0.0, p.z - z).length() / 9.0;
                let w = (-d * d).exp();
                sum += p.y * w;
                total += w;
            }
        }
        Vec3::new(x, sum / total, z)
    }

    fn form(
        &self,
        back: bool,
        a: (f32, f32),
        b: (f32, f32),
        reach: f32,
        rise: f32,
        tissue: Tissue,
    ) -> Form {
        let [from, to] = [a, b].map(|(x, y)| self.find(x, y, back));
        let outward = Vec3::new(0.0, 0.0, if back { -1.0 } else { 1.0 });
        let lean = Vec3::X * (0.5 * (a.0 + b.0) / 160.0);
        Form {
            from,
            to,
            reach,
            rise,
            out: (outward + lean).normalize(),
            tissue,
        }
    }
}

/// A flat part at the end of a limb.
#[derive(Clone, Copy, Debug)]
pub(super) struct Palm {
    pub from: Vec3,
    /// To the knuckles, and from the middle to the outermost of them.
    pub along: Vec3,
    pub across: Vec3,
    /// Out of the back of it, one long.
    pub back: Vec3,
}

/// Addresses on one body, for its left half.
pub(super) struct Chart {
    pub hand: Palm,
    pub foot: Palm,
    /// Both ends of the first bone of the thumb.
    pub thumb: [Vec3; 2],
    pub arm: Limb,
    pub forearm: Limb,
    pub thigh: Limb,
    pub shin: Limb,
    pub trunk: Trunk,
    /// The trunk once more, by the way around it. It runs down, so the left
    /// side has negative degrees.
    pub waist: Limb,
    pub neck: Limb,
    /// Size of the head against the woman's, and the height of the eyes.
    pub head: (f32, f32),
}

/// Every form of one mannequin, for its left half.
#[derive(Clone, Debug, Default)]
pub(super) struct Canon {
    broad: Vec<Form>,
    fine: Vec<Form>,
}

fn mirror(p: Vec3, n: Vec3) -> (Vec3, Vec3) {
    let side = if p.x < 0.0 { -1.0 } else { 1.0 };
    (p * Vec3::new(side, 1.0, 1.0), n * Vec3::new(side, 1.0, 1.0))
}

impl Chart {
    pub fn draw(body: &SculptedSubmesh, bones: &[SculptedBone]) -> Option<Self> {
        let joint = |role| {
            let bone = bones.iter().find(|b| b.role == role)?;
            Some(bone.head_rest * 1000.0)
        };
        let points: Vec<_> = body.vertices.iter().map(|v| v.pos * 1000.0).collect();
        // The bone with the largest share owns a vertex.
        let owner: Vec<_> = body
            .vertices
            .iter()
            .map(|v| {
                let k = (0..4).max_by(|&a, &b| v.weights[a].total_cmp(&v.weights[b]));
                bones
                    .get(usize::from(v.joints[k.unwrap_or(0)]))
                    .map(|b| b.role)
            })
            .collect();
        let owned = |roles: &[BoneRole]| -> Vec<bool> {
            let mine = |(o, p): (&Option<BoneRole>, &Vec3)| {
                p.x > 0.0 && o.is_some_and(|role| roles.contains(&role))
            };
            owner.iter().zip(&points).map(mine).collect()
        };
        let [shoulder, elbow, wrist] = [joint(UpperArmL)?, joint(LowerArmL)?, joint(HandL)?];
        let [hip, knee, ankle] = [joint(UpperLegL)?, joint(LowerLegL)?, joint(FootL)?];
        let arm_skin = owned(&[ClavicleL, UpperArmL, UpperArmTwistL, LowerArmL]);
        let forearm_skin = owned(&[UpperArmL, LowerArmL, ForearmTwistL, HandL]);
        let thigh_skin = owned(&[UpperLegL, UpperLegTwistL, LowerLegL]);
        let shin_skin = owned(&[UpperLegL, LowerLegL, FootL]);
        let arm = Limb::new(shoulder, elbow, &points, &arm_skin);
        let forearm = Limb::new(elbow, wrist, &points, &forearm_skin);
        let thigh = Limb::new(hip, knee, &points, &thigh_skin);
        let shin = Limb::new(knee, ankle, &points, &shin_skin);

        let sleeve = [UpperArmL, UpperArmTwistL, LowerArmL, ForearmTwistL, HandL];
        let trunk_skin: Vec<_> = owner
            .iter()
            .map(|o| o.is_none_or(|role| !sleeve.contains(&role)))
            .collect();
        let spine = |role, y: f32| joint(role).map(|j| (y, j.y));
        let mut heights: Vec<_> = [
            Some((1700.0, 1700.0 + joint(Head)?.y - 1483.3)),
            spine(Head, 1483.3),
            spine(Neck, 1401.0),
            spine(UpperArmL, 1324.6),
            spine(Chest, 1177.5),
            spine(Hips, 907.0),
            spine(LowerLegL, 506.0),
            Some((0.0, 0.0)),
        ]
        .into_iter()
        .flatten()
        .collect();
        heights.dedup_by(|a, b| a.0 >= b.0);
        let level = |y| super::couture::visage::curve(&heights, y);
        let half = |skin: &[bool]| -> Vec<bool> {
            let left = points.iter().map(|p| p.x > -4.0);
            left.zip(skin).map(|(left, &own)| left && own).collect()
        };
        let [chest, seat] = [1340.0, 880.0].map(|y| Vec3::new(0.0, level(y), -8.0));
        let waist = Limb::new(chest, seat, &points, &half(&trunk_skin));
        let throat: Vec<_> = owner
            .iter()
            .map(|o| o.is_some_and(|role| [UpperChest, Neck, Head].contains(&role)))
            .collect();
        let [low, high] =
            [(1390.0, -18.0), (1490.0, -8.0)].map(|(y, z)| Vec3::new(0.0, level(y), z));
        let neck = Limb::new(low, high, &points, &half(&throat));
        let eye = joint(EyeL)?;
        let head = (
            (points.iter().fold(0.0, |top: f32, p| top.max(p.y)) - eye.y) / 133.1,
            eye.y,
        );
        let named = |name: &str| {
            let bone = bones.iter().find(|b| b.name == name)?;
            Some(bone.head_rest * 1000.0)
        };
        let [first, last] = [named("Index_01.L")?, named("Little_01.L")?];
        let knuckles = 0.25 * (first + last + named("Middle_01.L")? + named("Ring_01.L")?);
        let along = knuckles - wrist;
        let across = 0.5 * (last - first);
        let back = along.cross(across).normalize_or(Vec3::X);
        let hand = Palm {
            from: wrist,
            along,
            across,
            // The palms face the thighs.
            back: back * back.x.signum(),
        };
        let along = joint(ToesL)? - ankle;
        let across = Vec3::X * (0.21 * along.length());
        let foot = Palm {
            from: ankle,
            along,
            across,
            back: along.cross(across).normalize_or(Vec3::Y),
        };
        let thumb = [named("Thumb_01.L")?, named("Thumb_02.L")?];
        let trunk = Trunk {
            heights,
            wide: shoulder.x / 149.7,
            normals: body.vertices.iter().map(|v| v.normal).collect(),
            body: points,
            owned: trunk_skin,
        };
        Some(Self {
            hand,
            foot,
            thumb,
            arm,
            forearm,
            thigh,
            shin,
            trunk,
            waist,
            neck,
            head,
        })
    }
}

impl Canon {
    /// Reads the addresses off the body and applies the broad forms to it.
    pub(super) fn sculpt(
        body: &mut SculptedSubmesh,
        bones: &[SculptedBone],
        eye: Vec3,
        gender: CharacterGender,
    ) -> Self {
        settle_neck(body, eye, gender);
        let Some(canon) = Self::read(body, bones, gender) else {
            return Self::default();
        };
        for v in &mut body.vertices {
            let (p, n) = mirror(v.pos * 1000.0, v.normal);
            let rise: f32 = canon.broad.iter().map(|f| f.at(p, n)).sum();
            v.pos += v.normal * (rise * 0.001);
        }
        settle_normals(body);
        // Addresses follow the finished control mesh.
        let fine = Self::read(body, bones, gender).map(|c| c.fine);
        Self {
            broad: canon.broad,
            fine: fine.unwrap_or_default(),
        }
    }

    /// Height of the narrow forms over the control mesh, in metres: those
    /// made by bones and those made by muscles.
    pub(super) fn relief(&self, p: Vec3, n: Vec3) -> [f32; 2] {
        let (p, n) = mirror(p * 1000.0, n);
        let mut rise = [0.0; 2];
        for f in &self.fine {
            rise[usize::from(f.tissue == Muscle)] += 0.001 * f.at(p, n);
        }
        rise
    }

    fn read(
        body: &SculptedSubmesh,
        bones: &[SculptedBone],
        gender: CharacterGender,
    ) -> Option<Self> {
        let Chart {
            arm,
            forearm,
            thigh,
            shin,
            trunk,
            ..
        } = Chart::draw(body, bones)?;
        let ankle = bones.iter().find(|b| b.role == FootL)?.head_rest * 1000.0;
        let female = gender == CharacterGender::Female;
        let mut fine = arm_forms(&arm, &forearm);
        fine.extend(leg_forms(&thigh, &shin));
        fine.extend(trunk_forms(&trunk, female));
        fine.extend(hand_forms(bones, &trunk.body));
        fine.extend(foot_forms(bones, ankle, &trunk.body));
        Some(Self {
            broad: broad_forms(&arm, &forearm, &thigh, &shin, female),
            fine,
        })
    }
}

impl super::CausalDeformParams {
    /// How strongly bones and muscles show through the skin.
    pub(super) fn definition(&self) -> [f32; 2] {
        // The illustrated characters are drawn with calmer bodies.
        let calm = if self.youthful() { 0.5 } else { 1.0 };
        let lean = calm * (1.0 - 0.7 * self.body_fat);
        [
            lean.clamp(0.2, 1.4),
            (lean * (1.0 + 1.3 * self.muscle_mass)).clamp(0.15, 2.4),
        ]
    }
}

/// Outlines of the limbs.
fn broad_forms(arm: &Limb, forearm: &Limb, thigh: &Limb, shin: &Limb, female: bool) -> Vec<Form> {
    let k = if female { 1.0 } else { 1.35 };
    let cap = if female { -4.6 } else { 2.4 };
    [
        // Shoulder cap, its foot, and the narrower lower half of the arm.
        arm.form((0.04, -70.0), (0.26, -84.0), 40.0, cap, Muscle),
        arm.form((0.10, 5.0), (0.26, 0.0), 30.0, 0.5 * cap, Muscle),
        arm.form((0.52, -85.0), (0.60, -85.0), 30.0, -2.6, Muscle),
        arm.form((0.28, 180.0), (0.48, 175.0), 34.0, 2.2 * k, Muscle),
        arm.form((0.55, 5.0), (0.66, 5.0), 30.0, 1.6 * k, Muscle),
        arm.form((0.90, -70.0), (0.94, -80.0), 24.0, -1.6, Muscle),
        arm.form((0.86, 100.0), (0.92, 90.0), 24.0, -1.2, Muscle),
        // The forearm swells below the elbow and runs out to a slim wrist.
        forearm.form((0.14, -70.0), (0.28, -75.0), 30.0, 3.0 * k, Muscle),
        forearm.form((0.14, 105.0), (0.26, 105.0), 28.0, 2.2 * k, Muscle),
        forearm.form((0.60, -90.0), (0.78, -90.0), 30.0, -1.6, Muscle),
        forearm.form((0.62, 90.0), (0.80, 90.0), 30.0, -1.2, Muscle),
        // Thigh: full in front and behind, drawn in towards the knee.
        thigh.form((0.26, -8.0), (0.48, -10.0), 58.0, 3.0 * k, Muscle),
        thigh.form((0.36, 170.0), (0.56, 170.0), 48.0, 3.0, Muscle),
        thigh.form((0.72, -95.0), (0.86, -90.0), 44.0, -3.4, Muscle),
        thigh.form((0.70, 95.0), (0.80, 95.0), 40.0, -2.4, Muscle),
        thigh.form((0.90, 180.0), (1.0, 180.0), 38.0, -4.6, Muscle),
        thigh.form((1.0, -90.0), (1.03, -90.0), 26.0, -2.8, Bone),
        thigh.form((1.0, 90.0), (1.03, 90.0), 26.0, -2.4, Bone),
        // Calf: high and full on the inner side, long taper to the heel.
        shin.form((0.18, 135.0), (0.32, 130.0), 38.0, 5.0 * k, Muscle),
        shin.form((0.14, -130.0), (0.28, -120.0), 36.0, 3.6 * k, Muscle),
        shin.form((0.56, 175.0), (0.72, 180.0), 42.0, -5.4, Muscle),
        shin.form((0.58, -100.0), (0.76, -100.0), 36.0, -3.0, Muscle),
        shin.form((0.60, 100.0), (0.78, 100.0), 36.0, -2.6, Muscle),
        shin.form((0.88, -90.0), (0.90, -90.0), 24.0, -2.0, Bone),
        shin.form((0.86, 90.0), (0.88, 90.0), 24.0, -1.6, Bone),
    ]
    .to_vec()
}

fn arm_forms(arm: &Limb, forearm: &Limb) -> Vec<Form> {
    vec![
        // Borders of the shoulder cap meet halfway down the outer side.
        arm.form((0.12, 25.0), (0.46, -72.0), 9.0, -1.9, Muscle),
        arm.form((0.14, -165.0), (0.46, -100.0), 9.0, -1.6, Muscle),
        arm.form((0.42, 8.0), (0.76, 12.0), 16.0, 1.7, Muscle),
        arm.form((0.34, 82.0), (0.84, 72.0), 9.0, -1.4, Muscle),
        arm.form((0.52, -62.0), (0.90, -58.0), 9.0, -1.2, Muscle),
        arm.form((0.24, -150.0), (0.52, -142.0), 14.0, 1.7, Muscle),
        arm.form((0.26, 150.0), (0.56, 146.0), 14.0, 1.3, Muscle),
        arm.form((0.66, 180.0), (0.90, 180.0), 13.0, -1.8, Muscle),
        // Elbow: the bony point, both sides and the crook.
        arm.form((0.99, 178.0), (1.02, -178.0), 10.0, 3.6, Bone),
        arm.form((0.98, 98.0), (0.99, 98.0), 9.0, 2.8, Bone),
        arm.form((0.97, -104.0), (0.98, -104.0), 9.0, 1.5, Bone),
        arm.form((0.97, -140.0), (1.0, -138.0), 8.0, -2.2, Bone),
        arm.form((0.97, 138.0), (1.0, 138.0), 8.0, -2.0, Bone),
        arm.form((0.99, -4.0), (1.03, 20.0), 12.0, -2.0, Muscle),
        forearm.form((0.04, -48.0), (0.42, -14.0), 12.0, 1.8, Muscle),
        forearm.form((0.08, -100.0), (0.50, -108.0), 8.0, -1.2, Muscle),
        forearm.form((0.10, 176.0), (0.88, -170.0), 5.5, 1.0, Bone),
        forearm.form((0.92, -148.0), (0.94, -148.0), 7.0, 3.0, Bone),
        forearm.form((0.95, -14.0), (0.98, -10.0), 7.5, 1.3, Bone),
        forearm.form((0.74, 100.0), (0.99, 96.0), 4.0, 1.1, Muscle),
        forearm.form((0.74, 76.0), (0.99, 80.0), 4.0, 0.9, Muscle),
    ]
}

fn leg_forms(thigh: &Limb, shin: &Limb) -> Vec<Form> {
    vec![
        thigh.form((0.22, -2.0), (0.70, 2.0), 22.0, 1.5, Muscle),
        thigh.form((0.80, 48.0), (0.91, 42.0), 16.0, 3.4, Muscle),
        thigh.form((0.52, -52.0), (0.84, -44.0), 17.0, 1.8, Muscle),
        thigh.form((0.36, -96.0), (0.90, -84.0), 10.0, -1.7, Muscle),
        thigh.form((0.14, 26.0), (0.70, 74.0), 11.0, -1.4, Muscle),
        thigh.form((0.92, 0.0), (0.93, 0.0), 11.0, -1.6, Muscle),
        // Knee cap, the hollows beside it and the tendon below.
        thigh.form((0.975, -3.0), (1.0, 3.0), 14.0, 4.0, Bone),
        thigh.form((0.97, 50.0), (1.01, 48.0), 10.0, -2.9, Bone),
        thigh.form((0.97, -50.0), (1.01, -48.0), 10.0, -2.9, Bone),
        shin.form((0.01, 0.0), (0.07, 0.0), 6.5, 1.5, Bone),
        shin.form((0.08, 0.0), (0.09, 0.0), 9.0, 2.2, Bone),
        // Hollow of the knee between its two tendons.
        thigh.form((0.99, 180.0), (1.03, 180.0), 18.0, -3.4, Muscle),
        thigh.form((0.88, 148.0), (1.03, 144.0), 6.0, 1.9, Muscle),
        thigh.form((0.88, -148.0), (1.03, -144.0), 6.0, 2.1, Muscle),
        // Shin bone with its flat inner face, two heads of the calf.
        shin.form((0.12, -6.0), (0.82, 12.0), 6.0, 1.3, Bone),
        shin.form((0.20, 38.0), (0.76, 42.0), 12.0, -1.2, Bone),
        shin.form((0.14, 150.0), (0.34, 146.0), 20.0, 2.4, Muscle),
        shin.form((0.12, -150.0), (0.30, -146.0), 18.0, 2.0, Muscle),
        shin.form((0.08, 180.0), (0.36, 180.0), 8.0, -1.8, Muscle),
        shin.form((0.42, 150.0), (0.44, 165.0), 11.0, -1.7, Muscle),
        shin.form((0.38, -146.0), (0.40, -165.0), 11.0, -1.4, Muscle),
        // Heel tendon and ankle bones, the outer one lower.
        shin.form((0.62, 180.0), (0.93, 180.0), 7.0, 1.8, Bone),
        shin.form((0.78, 144.0), (0.91, 140.0), 11.0, -2.8, Bone),
        shin.form((0.78, -144.0), (0.93, -140.0), 11.0, -2.8, Bone),
        shin.form((0.935, 86.0), (0.95, 86.0), 11.0, 3.2, Bone),
        shin.form((0.965, -96.0), (0.98, -96.0), 10.5, 3.4, Bone),
    ]
}

fn trunk_forms(t: &Trunk, female: bool) -> Vec<Form> {
    let f = |a, b, reach, rise, tissue| t.form(false, a, b, reach, rise, tissue);
    let b = |p, q, reach, rise, tissue| t.form(true, p, q, reach, rise, tissue);
    let mut forms = vec![
        // Collar bone, the hollows around it and the notch between the two.
        f((13.0, 1359.0), (62.0, 1360.0), 7.0, 3.4, Bone),
        f((62.0, 1360.0), (124.0, 1372.0), 7.5, 3.2, Bone),
        f((40.0, 1380.0), (92.0, 1387.0), 12.0, -3.6, Bone),
        f((44.0, 1342.0), (104.0, 1350.0), 12.0, -1.6, Bone),
        f((0.0, 1364.0), (0.0, 1370.0), 8.5, -3.8, Bone),
        f((11.0, 1374.0), (26.0, 1420.0), 7.0, 2.0, Muscle),
        // Midline, edge of the ribs, straight and slanting belly muscles.
        f((0.0, 1336.0), (0.0, 1250.0), 9.0, -1.5, Bone),
        f((14.0, 1174.0), (64.0, 1140.0), 11.0, 1.5, Bone),
        f((64.0, 1140.0), (104.0, 1112.0), 11.0, 1.3, Bone),
        f((0.0, 1164.0), (0.0, 1082.0), 8.0, -2.2, Muscle),
        f((0.0, 1034.0), (0.0, 1000.0), 8.0, -0.9, Muscle),
        f((56.0, 1140.0), (60.0, 1036.0), 11.0, -1.8, Muscle),
        f((28.0, 1140.0), (27.0, 1070.0), 17.0, 1.3, Muscle),
        f((0.0, 1052.0), (0.0, 1053.0), 5.5, -4.6, Muscle),
        f((-7.0, 1060.5), (7.0, 1060.5), 4.5, 1.1, Muscle),
        // Point of the hip and the crease that runs down from it.
        f((116.0, 1006.0), (121.0, 1012.0), 13.0, 3.0, Bone),
        f((108.0, 986.0), (42.0, 912.0), 10.0, -2.2, Muscle),
        // Back: furrow of the spine between two long muscles.
        b((0.0, 1360.0), (0.0, 1180.0), 10.0, -3.0, Muscle),
        b((0.0, 1180.0), (0.0, 1010.0), 11.0, -4.4, Muscle),
        b((30.0, 1160.0), (28.0, 1024.0), 16.0, 2.8, Muscle),
        b((0.0, 1394.0), (0.0, 1396.0), 10.0, 2.4, Bone),
        // Shoulder blade: inner edge, lower corner and the ridge across it.
        b((58.0, 1326.0), (68.0, 1240.0), 11.0, 2.6, Bone),
        b((68.0, 1240.0), (74.0, 1222.0), 13.0, 2.2, Bone),
        b((40.0, 1318.0), (50.0, 1232.0), 11.0, -2.0, Muscle),
        b((62.0, 1336.0), (128.0, 1358.0), 9.0, 1.7, Bone),
        b((96.0, 1200.0), (112.0, 1236.0), 13.0, -1.3, Muscle),
        b((36.0, 1001.0), (37.0, 1002.0), 7.5, -2.8, Bone),
    ];
    if female {
        // Shallow crease that sets the seat apart from the thigh.
        forms.extend([
            b((34.0, 818.0), (66.0, 810.0), 9.0, -3.2, Muscle),
            b((66.0, 810.0), (104.0, 818.0), 9.0, -2.6, Muscle),
        ]);
    } else {
        // Lower edge of the chest muscle, and the bands across the belly.
        forms.extend([
            f((14.0, 1240.0), (70.0, 1226.0), 12.0, -3.0, Muscle),
            f((70.0, 1226.0), (112.0, 1250.0), 12.0, -2.8, Muscle),
            f((36.0, 1268.0), (92.0, 1276.0), 30.0, 2.2, Muscle),
            f((8.0, 1128.0), (48.0, 1130.0), 7.0, -1.8, Muscle),
            f((8.0, 1090.0), (48.0, 1092.0), 7.0, -1.8, Muscle),
        ]);
    }
    forms
}

/// The skin closest to a line that leaves a point.
fn above(points: &[Vec3], from: Vec3, way: Vec3, reach: f32) -> Vec3 {
    let (mut sum, mut total) = (0.0, 1e-6);
    for p in points {
        let d = *p - from;
        let up = d.dot(way);
        if (0.0..reach).contains(&up) {
            let off = (d - way * up).length() / 5.0;
            let w = (-off * off).exp();
            sum += up * w;
            total += w;
        }
    }
    from + way * (sum / total)
}

/// Knuckles, tendons and the pads of the palm. The back of the resting hand
/// faces away from the body.
fn hand_forms(bones: &[SculptedBone], points: &[Vec3]) -> Vec<Form> {
    let find = |name: &str| bones.iter().find(|b| b.name == name);
    let Some(hand) = find("Hand.L") else {
        return Vec::new();
    };
    let wrist = hand.head_rest * 1000.0;
    let near: Vec<_> = points
        .iter()
        .copied()
        .filter(|p| p.x > 0.0 && p.distance(wrist) < 240.0)
        .collect();
    let mut forms = Vec::new();
    let mut knuckles = Vec::new();
    for finger in ["Index", "Middle", "Ring", "Little"] {
        let (Some(a), Some(b)) = (
            find(&format!("{finger}_01.L")),
            find(&format!("{finger}_02.L")),
        ) else {
            continue;
        };
        knuckles.push((a.head_rest * 1000.0, b.head_rest * 1000.0));
    }
    let [Some(first), Some(last)] = [knuckles.first(), knuckles.last()] else {
        return forms;
    };
    // The row of knuckles and the middle of the hand span its back.
    let row = (last.0 - first.0).normalize_or(Vec3::NEG_Z);
    let along = ((first.0 + last.0) * 0.5 - wrist).normalize_or(Vec3::NEG_Y);
    let mut back = row.cross(along).normalize_or(Vec3::X);
    if back.x < 0.0 {
        back = -back;
    }
    let mut push = |from: Vec3, to: Vec3, reach: f32, rise: f32, out: Vec3, tissue| {
        forms.push(Form {
            from,
            to,
            reach,
            rise,
            out,
            tissue,
        });
    };
    let up = |p: Vec3| above(&near, p, back, 26.0);
    let palm = |p: Vec3| above(&near, p, -back, 30.0);
    for (i, &(root, middle)) in knuckles.iter().enumerate() {
        let knuckle = up(root);
        push(knuckle, knuckle, 7.0, 1.7, back, Bone);
        push(up(middle), up(middle), 5.4, 0.8, back, Bone);
        let start = wrist + row * (i as f32 - 1.5) * 6.0 + along * 26.0;
        push(up(start), up(root - along * 10.0), 4.4, 0.5, back, Bone);
        if let Some(&(next, _)) = knuckles.get(i + 1) {
            let gap = up((root + next) * 0.5 + along * 2.0);
            push(gap, gap, 6.0, -1.4, back, Bone);
        }
    }
    // Ball of the thumb, outer edge and the hollow of the palm.
    let middle = (first.0 + last.0) * 0.5;
    let ball = palm(wrist.lerp(first.0, 0.38) - row * 9.0);
    push(ball, ball, 13.0, 2.4, -back, Bone);
    let edge = palm(wrist.lerp(last.0, 0.46) + row * 4.0);
    push(edge, edge, 11.0, 1.6, -back, Bone);
    let hollow = palm(wrist.lerp(middle, 0.62));
    push(hollow, hollow, 12.0, -2.6, -back, Bone);
    forms
}

/// Tendons over the instep, ball and arch of the foot.
fn foot_forms(bones: &[SculptedBone], ankle: Vec3, points: &[Vec3]) -> Vec<Form> {
    let Some(toes) = bones.iter().find(|b| b.name == "Toes.L") else {
        return Vec::new();
    };
    let ball = toes.head_rest * 1000.0;
    let near: Vec<_> = points
        .iter()
        .copied()
        .filter(|p| p.x > 0.0 && p.y < ankle.y + 30.0)
        .collect();
    let along = (ball - ankle).with_y(0.0).normalize_or(Vec3::Z);
    let across = Vec3::Y.cross(along);
    let mut forms = Vec::new();
    for k in 0..4 {
        let side = 16.0 - 11.5 * k as f32;
        let from = ankle + along * 44.0 + across * (side * -0.35) - Vec3::Y * 22.0;
        let to = ball - across * side - Vec3::Y * 6.0;
        let [a, b] = [from, to].map(|p| above(&near, p, Vec3::Y, 70.0));
        forms.push(Form {
            from: a,
            to: b,
            reach: 4.4,
            rise: 0.7,
            out: Vec3::Y,
            tissue: Bone,
        });
    }
    forms
}

/// Brings throat and nape onto the slimmer column of the sculpted neck. The
/// jaw keeps its own shape, and the shoulders take over below.
fn settle_neck(body: &mut SculptedSubmesh, eye: Vec3, gender: CharacterGender) {
    let solid = Solid::new(gender);
    let ramp = super::couture::visage::ramp;
    let origin = Vec3::new(0.0, eye.y, 0.0);
    let mut moved = false;
    for v in &mut body.vertices {
        let p = (v.pos - origin) * 1000.0;
        // Lining of the mouth hangs down to the same height.
        if !(-168.0..-40.0).contains(&p.y) || p.x.abs() > 90.0 || v.uv.x > 0.755 && v.uv.y < 0.14 {
            continue;
        }
        let throat = ramp(-106.0, -122.0, p.y);
        let nape = ramp(-44.0, -72.0, p.y);
        let w = Solid::share(p) * (nape + (throat - nape) * ramp(-26.0, 12.0, p.z));
        if w > 0.0 {
            let to = solid.column(p);
            v.pos += (to - p) * (0.001 * w);
            moved = true;
        }
    }
    if moved {
        settle_normals(body);
    }
}

/// Area-weighted normals of the control mesh, shared across texture seams.
fn settle_normals(body: &mut SculptedSubmesh) {
    let mut sum = vec![Vec3::ZERO; body.weld_group_count as usize];
    for t in body.indices.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| body.vertices[i as usize].pos);
        let area = (b - a).cross(c - a);
        for &i in t {
            sum[body.seam_weld_groups[i as usize] as usize] += area;
        }
    }
    for (v, &g) in body.vertices.iter_mut().zip(&body.seam_weld_groups) {
        v.normal = sum[g as usize].normalize_or(v.normal);
    }
}
