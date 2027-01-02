//! What swings on an avatar and what holds it back. Colliders are measured on
//! the figure in its clothes. Whatever rests on the body starts outside of it.
use super::super::{Chain, Figure, Finish, Loose, Vec3};
use studio_math::closest_point_on_segment;

/// A capsule that moves with a joint, or a ball where both ends meet.
#[derive(Clone, Debug, PartialEq)]
pub struct Collider {
    pub name: &'static str,
    pub joint: usize,
    /// Seen from the joint.
    pub ends: [Vec3; 2],
    pub radius: f32,
}

/// One joint of a chain that swings, metres and the units of VRM 1.0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
    pub joint: usize,
    /// Size of the part that must stay outside of the colliders.
    pub radius: f32,
    pub stiffness: f32,
    pub gravity: f32,
    pub drag: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spring {
    pub name: String,
    pub links: Vec<Link>,
    /// Numbers of the colliders that hold this chain.
    pub colliders: Vec<usize>,
}

/// Capsules beside a leg that only hold cloth.
const BESIDE: &str = "Beside";

/// A stretch of a limb with half of its width and of its depth.
#[derive(Clone, Copy)]
struct Part {
    joint: usize,
    ends: [Vec3; 2],
    wide: f32,
    deep: f32,
}

/// Points of the skin and of the clothes that follow the body.
struct Body<'a> {
    figure: &'a Figure,
    get: &'a dyn Fn(&str) -> Option<usize>,
    points: Vec<(Vec3, usize)>,
}

/// Value below which this share of the numbers lies.
fn quantile(mut all: Vec<f32>, share: f32) -> Option<f32> {
    all.sort_by(f32::total_cmp);
    let last = all.len().checked_sub(1)?;
    all.get((last as f32 * share).round() as usize).copied()
}

impl<'a> Body<'a> {
    fn new(figure: &'a Figure, get: &'a dyn Fn(&str) -> Option<usize>) -> Self {
        let worn = |name: &str| {
            !["Hair", "Hat", "Headwear", "Drawn"]
                .iter()
                .any(|n| name.contains(n))
        };
        let solid = |f: Finish| matches!(f, Finish::Skin | Finish::Painted | Finish::Dyed(_));
        let mut points = Vec::new();
        for m in &figure.meshes {
            if !worn(&m.name) || !solid(m.finish) {
                continue;
            }
            for (v, (joints, weights)) in m.vertices.iter().zip(m.joints.iter().zip(&m.weights)) {
                let most = (0..4).max_by(|&a, &b| weights[a].total_cmp(&weights[b]));
                let joint = usize::from(joints[most.unwrap_or(0)]);
                if !figure.joints[joint].loose {
                    points.push((v.pos, joint));
                }
            }
        }
        Self {
            figure,
            get,
            points,
        }
    }

    fn at(&self, joint: usize) -> Vec3 {
        self.figure.joints[joint].head
    }

    fn on(&self, allowed: impl Fn(&str) -> bool) -> Vec<Vec3> {
        let joints: Vec<bool> = self
            .figure
            .joints
            .iter()
            .map(|j| allowed(&j.name))
            .collect();
        let points = self.points.iter().filter(|(_, j)| joints[*j]);
        points.map(|(p, _)| *p).collect()
    }

    fn collider(
        &self,
        name: &'static str,
        joint: usize,
        ends: [Vec3; 2],
        radius: f32,
    ) -> Option<Collider> {
        let at = self.at(joint);
        (radius > 0.005 && radius.is_finite()).then(|| Collider {
            name,
            joint,
            ends: ends.map(|p| p - at),
            radius,
        })
    }

    /// A lying capsule that fills the trunk at one height.
    fn slab(&self, name: &'static str, bone: &str, height: f32) -> Option<Collider> {
        const LIMBS: [&str; 18] = [
            "UpperArm",
            "LowerArm",
            "Forearm",
            "Hand",
            "Metacarpal",
            "Thumb",
            "Index",
            "Middle",
            "Ring",
            "Little",
            "UpperLeg",
            "LowerLeg",
            "Foot",
            "Toes",
            "Heel",
            "Head",
            "Jaw",
            "Neck",
        ];
        const BINS: usize = 7;
        let mut row = self.on(|name| !LIMBS.iter().any(|limb| name.starts_with(limb)));
        row.retain(|p| (p.y - height).abs() < 0.035);
        let wide = quantile(row.iter().map(|p| p.x.abs()).collect(), 0.97)?;
        let mut sides = [Vec::new(), Vec::new()];
        for i in 0..BINS {
            let from = (i as f32 / BINS as f32 * 2.0 - 1.0) * 0.62 * wide;
            let bin = row
                .iter()
                .filter(|p| p.x >= from && p.x < from + 1.24 * wide / BINS as f32);
            let (lo, hi) = bin.fold((f32::MAX, f32::MIN), |(lo, hi), p| {
                (lo.min(p.z), hi.max(p.z))
            });
            if lo < hi {
                sides[0].push(lo);
                sides[1].push(hi);
            }
        }
        let [back, front] = sides.map(|side| quantile(side, 0.5));
        let (back, front) = (back?, front?);
        let radius = 0.5 * (front - back);
        let middle = Vec3::new(0.0, height, 0.5 * (front + back));
        let reach = Vec3::X * (wide - radius).max(0.0);
        let ends = [middle - reach, middle + reach];
        self.collider(name, (self.get)(bone)?, ends, radius)
    }

    /// Measures a part of a limb. `more` are joints inside of it. `share` of
    /// the slices are thinner than the answer, every slice counts the same.
    fn limb(&self, [from, to, more]: [&str; 3], part: [f32; 2], share: f32) -> Option<Part> {
        const SLICES: usize = 8;
        let (joint, next) = ((self.get)(from)?, (self.get)(to)?);
        let start = self.at(joint);
        let axis = self.at(next) - start;
        let across = if axis.x.abs() > axis.y.abs() {
            [Vec3::Y, Vec3::Z]
        } else {
            [Vec3::X, Vec3::Z]
        };
        let mut slices = vec![Vec::new(); SLICES];
        for p in self.on(|n| n == from || n == more) {
            let t = (p - start).dot(axis) / axis.length_squared();
            let slice = (t - part[0]) / (part[1] - part[0]) * SLICES as f32;
            if (0.0..SLICES as f32).contains(&slice) {
                slices[slice as usize].push(p - start - axis * t);
            }
        }
        let mut halves = [Vec::new(), Vec::new()];
        let mut middle = Vec3::ZERO;
        for slice in slices {
            let ranges = across.map(|way| {
                let row: Vec<f32> = slice.iter().map(|p| p.dot(way)).collect();
                Some((quantile(row.clone(), 0.03)?, quantile(row, 0.97)?))
            });
            if let [Some(wide), Some(deep)] = ranges {
                for (k, (low, high)) in [wide, deep].into_iter().enumerate() {
                    halves[k].push(0.5 * (high - low));
                    middle += across[k] * 0.5 * (low + high);
                }
            }
        }
        middle /= halves[0].len().max(1) as f32;
        let [wide, deep] = halves.map(|all| quantile(all, share));
        Some(Part {
            joint,
            ends: part.map(|t| start + axis * t + middle),
            wide: wide?,
            deep: deep?,
        })
    }

    fn round(&self, name: &'static str, part: Option<Part>) -> Option<Collider> {
        let part = part?;
        let radius = 0.5 * (part.wide + part.deep);
        self.collider(name, part.joint, part.ends, radius)
    }

    /// Both legs. Capsules beside each other make every leg a board as wide
    /// as the body for the cloth behind and in front of it. A single one
    /// would part two chains and step through between them.
    fn legs(&self) -> Vec<Option<Collider>> {
        let mut all = Vec::new();
        for (names, side) in [
            (["Thigh.L", "Knee.L", "Shin.L"], "L"),
            (["Thigh.R", "Knee.R", "Shin.R"], "R"),
        ] {
            let own = |bone: &str| format!("{bone}.{side}");
            let [hip, knee, ankle, twist] =
                ["UpperLeg", "LowerLeg", "Foot", "UpperLegTwist"].map(own);
            let thigh = [hip.as_str(), &knee, &twist];
            let parts = [
                self.limb(thigh, [0.12, 0.50], 0.5),
                self.limb(thigh, [0.50, 1.0], 0.7),
                self.limb([&knee, &ankle, ""], [0.0, 0.92], 0.5),
            ];
            for ((name, part), count) in names.into_iter().zip(parts).zip([4, 4, 6]) {
                all.push(self.round(name, part));
                let Some(part) = part else { continue };
                // From beyond the middle of the body to the outer side.
                all.extend((0..count).map(|i| {
                    let share = -1.5 + 2.5 * i as f32 / (count - 1) as f32;
                    let aside = Vec3::X * (share * self.at(part.joint).x);
                    let ends = part.ends.map(|p| p + aside);
                    self.collider(BESIDE, part.joint, ends, part.deep)
                }));
            }
        }
        all
    }

    /// The skull above the eyes and the face with the nape below them.
    fn head(&self, eyes: Vec3) -> [Option<Collider>; 2] {
        let skin = self.on(|name| matches!(name, "Head" | "Jaw"));
        let top = skin.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        let chin = skin
            .iter()
            .filter(|p| p.z > eyes.z - 0.03)
            .map(|p| p.y)
            .fold(f32::MAX, f32::min);
        let part = |name, low: f32, high: f32, level: &dyn Fn(f32) -> f32, share: f32| {
            let wide = skin.iter().filter(|p| p.y > low && p.y < high);
            let wide = share * quantile(wide.map(|p| p.x.abs()).collect(), 0.90)?;
            let y = level(wide);
            let row = skin.iter().filter(|p| (p.y - y).abs() < 0.012);
            let depth: Vec<f32> = row.filter(|p| p.x.abs() < 0.05).map(|p| p.z).collect();
            let (back, front) = (quantile(depth.clone(), 0.02)?, quantile(depth, 0.90)?);
            let middle = 0.5 * (back + front);
            let reach = (0.5 * (front - back) - wide).max(0.0);
            let ends = [middle - reach, middle + reach].map(|z| Vec3::new(0.0, y, z));
            self.collider(name, (self.get)("Head")?, ends, wide)
        };
        let mouth = eyes.y + 0.62 * (chin - eyes.y);
        [
            part(
                "Skull",
                eyes.y + 0.025,
                top - 0.035,
                &|wide| top - wide,
                1.0,
            ),
            part("Face", mouth - 0.012, mouth + 0.012, &|_| mouth, 0.92),
        ]
    }

    fn colliders(&self, eyes: Vec3) -> Vec<Collider> {
        let between = |a: &str, b: &str, share: f32| {
            let [a, b] = [a, b].map(|n| (self.get)(n).map(|j| self.at(j).y));
            Some(a? + (b? - a?) * share)
        };
        let slab = |name, bone, height: Option<f32>| self.slab(name, bone, height?);
        let mut all = Vec::from(self.head(eyes));
        all.extend([
            self.round("Neck", self.limb(["Neck", "Head", ""], [0.0, 1.0], 0.4)),
            slab(
                "Shoulders",
                "UpperChest",
                between("UpperChest", "Neck", 0.25),
            ),
            slab("Chest", "Chest", between("Chest", "UpperChest", 0.45)),
            slab("Waist", "Spine", between("Spine", "UpperSpine", 0.5)),
            slab("Hips", "Hips", between("Hips", "Spine", 0.15)),
        ]);
        for (name, side) in [("Arm.L", "L"), ("Arm.R", "R")] {
            let own = ["UpperArm", "LowerArm", "UpperArmTwist"].map(|b| format!("{b}.{side}"));
            let arm = self.limb([&own[0], &own[1], &own[2]], [0.10, 1.0], 0.4);
            all.push(self.round(name, arm));
        }
        all.extend(self.legs());
        all.into_iter().flatten().collect()
    }
}

/// Which colliders a kind of chain can meet at all. Only hair below the hips
/// reaches the legs.
fn meets(kind: Loose, low: bool, name: &str) -> bool {
    let leg = ["Thigh", "Knee", "Shin"]
        .iter()
        .any(|n| name.starts_with(n));
    match kind {
        Loose::Hair => name != BESIDE && (low || !leg),
        Loose::Skirt | Loose::Coat => leg || name == BESIDE || name == "Hips",
    }
}

fn links(figure: &Figure, chain: &Chain) -> Vec<Link> {
    let nodes = &figure.joints[chain.first..chain.first + chain.count];
    let long: f32 = nodes
        .windows(2)
        .map(|w| w[0].head.distance(w[1].head))
        .sum();
    // Short locks keep their shape, long ones flow.
    let short = 1.0 + 0.6 * (1.0 - long / 0.16).clamp(0.0, 1.0);
    (0..chain.count)
        .map(|k| {
            let t = k as f32 / (chain.count - 1).max(1) as f32;
            let (radius, stiffness, gravity, drag) = match chain.kind {
                Loose::Hair => (
                    0.008,
                    (2.2 - 1.6 * t) * short,
                    0.05 + 0.10 * long.min(1.0),
                    0.42,
                ),
                // Their cut is how they hang, so little is left for gravity.
                Loose::Skirt => (0.012, 1.5 - 0.8 * t, 0.06, 0.50),
                Loose::Coat => (0.012, 1.2 - 0.7 * t, 0.08, 0.50),
            };
            Link {
                joint: chain.first + k,
                radius,
                stiffness,
                gravity,
                drag,
            }
        })
        .collect()
}

/// Colliders and springs of a figure in the T-pose. `eyes` is the middle
/// between them.
pub(super) fn rig(
    figure: &Figure,
    get: impl Fn(&str) -> Option<usize>,
    eyes: Vec3,
) -> (Vec<Collider>, Vec<Spring>) {
    /// A collider gives way by this share of its size at most, and never
    /// farther than this. A chain that lies deeper does not meet it.
    const GIVE: f32 = 0.16;
    const MOST: f32 = 0.014;
    let mut colliders = Body::new(figure, &get).colliders(eyes);
    let gap = |c: &Collider, links: &[Link]| {
        let ends = c.ends.map(|p| p + figure.joints[c.joint].head);
        let tails = links.windows(2).map(|pair| {
            let tail = figure.joints[pair[1].joint].head;
            tail.distance(closest_point_on_segment(tail, ends[0], ends[1])) - pair[0].radius
        });
        tails.fold(f32::INFINITY, f32::min) - c.radius
    };
    let hips = get("Hips").map_or(0.0, |j| figure.joints[j].head.y);
    let mut slack = vec![0.0f32; colliders.len()];
    let mut springs = Vec::new();
    for chain in &figure.chains {
        let links = links(figure, chain);
        let nodes = &figure.joints[chain.first..chain.first + chain.count];
        let low = nodes.iter().any(|n| n.head.y < hips);
        let mut held = Vec::new();
        for (i, c) in colliders.iter().enumerate() {
            let gap = gap(c, &links);
            if meets(chain.kind, low, c.name) && gap > -MOST.min(GIVE * c.radius) {
                slack[i] = slack[i].min(gap);
                held.push(i);
            }
        }
        let name = &figure.joints[chain.first].name;
        springs.push(Spring {
            name: name.trim_end_matches("_0").to_owned(),
            links,
            colliders: held,
        });
    }
    for (c, slack) in colliders.iter_mut().zip(slack) {
        c.radius += slack;
    }
    (colliders, springs)
}
