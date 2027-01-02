//! The skeleton. Every bone is a blend of simple bodies set between the
//! joints and at a fixed depth under the skin, so that a bony place on the
//! figure has its bone right below. Millimetres, the left side; the right one
//! is its mirror image.
use super::{
    canon::{Chart, Limb},
    couture::{solid::Solid as Head, visage::curve},
    muscles::At::{self, *},
    shell::Shell,
    smoothstep01,
    solid::{along, mesh, Form::*, Mesh, Sampled, Solid},
    CharacterGender, Quat, SculptedBone, Vec3,
};
use std::f32::consts::{PI, TAU};

/// Bone, cartilage and the dark of a hollow.
const BONE: u8 = 0;
const GRISTLE: u8 = 1;
const DARK: u8 = 2;

/// A part of the skeleton, named as in the files without the sex.
pub(super) struct Part {
    pub name: String,
    pub material: u8,
    /// The joint it moves with.
    pub joint: String,
    pub mesh: Mesh,
}

/// The body that the skeleton stands in.
pub(super) struct Site<'a> {
    pub chart: &'a Chart,
    pub bones: &'a [SculptedBone],
    pub skin: &'a Shell,
    pub flesh: &'a Shell,
    /// Distance to the skin of the head from its eye line, without the neck.
    pub head: &'a Sampled,
    pub gender: CharacterGender,
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

fn ball(at: Vec3, r: f32) -> super::solid::Form {
    Egg(at, Vec3::splat(r), Quat::IDENTITY)
}

/// A bent bar of oval section. `up` and `out` are its half axes at each point.
fn bar(points: &[(Vec3, Vec3, Vec3)]) -> Mesh {
    const AROUND: u32 = 10;
    let mut mesh = Mesh::default();
    let last = points.len() - 1;
    for (i, &(at, up, out)) in points.iter().enumerate() {
        for k in 0..AROUND {
            let (s, c) = (TAU * k as f32 / AROUND as f32).sin_cos();
            mesh.points.push(at + out * c + up * s);
            let normal = out / out.length_squared() * c + up / up.length_squared() * s;
            mesh.normals.push(normal.normalize_or(Vec3::Y));
        }
        if i > 0 {
            let (a, b) = ((i as u32 - 1) * AROUND, i as u32 * AROUND);
            for k in 0..AROUND {
                let n = (k + 1) % AROUND;
                mesh.faces.push([a + k, b + k, b + n]);
                mesh.faces.push([a + k, b + n, a + n]);
            }
        }
    }
    for (row, ahead) in [
        (0, points[0].0 - points[1].0),
        (last, points[last].0 - points[last - 1].0),
    ] {
        let (at, up, _) = points[row];
        let tip = mesh.points.len() as u32;
        mesh.points
            .push(at + ahead.normalize_or(Vec3::Y) * 0.5 * up.length());
        mesh.normals.push(ahead.normalize_or(Vec3::Y));
        let first = row as u32 * AROUND;
        for k in 0..AROUND {
            let n = (k + 1) % AROUND;
            let face = if row == 0 {
                [first + k, first + n, tip]
            } else {
                [first + n, first + k, tip]
            };
            mesh.faces.push(face);
        }
    }
    mesh.shade = vec![0.0; mesh.points.len()];
    // Sections run the way that makes the first face look out.
    let face = mesh.faces[0].map(|i| i as usize);
    let [a, b, c] = face.map(|i| mesh.points[i]);
    if (b - a).cross(c - a).dot(mesh.normals[face[0]]) < 0.0 {
        for f in &mut mesh.faces {
            f.swap(1, 2);
        }
    }
    mesh
}

/// A tooth: a box with very round edges.
fn tooth(at: Vec3, half: Vec3, turn: Quat) -> Mesh {
    const AROUND: u32 = 8;
    const ROWS: u32 = 5;
    let mut mesh = Mesh::default();
    let bend = |s: f32| s.signum() * s.abs().powf(0.55);
    for r in 0..=ROWS {
        let (out, up) = match r {
            0 => (0.0, 1.0),
            ROWS => (0.0, -1.0),
            _ => (PI * r as f32 / ROWS as f32).sin_cos(),
        };
        for k in 0..AROUND {
            let turned = TAU * k as f32 / AROUND as f32;
            let unit = v(out * turned.cos(), up, out * turned.sin());
            let q = v(
                bend(out) * bend(turned.cos()),
                bend(up),
                bend(out) * bend(turned.sin()),
            );
            mesh.points.push(at + turn * (q * half));
            mesh.normals
                .push(turn * (unit / half).normalize_or(Vec3::Y));
            mesh.shade.push(0.0);
        }
    }
    for r in 0..ROWS {
        for k in 0..AROUND {
            let n = (k + 1) % AROUND;
            let [a, b] = [r * AROUND, (r + 1) * AROUND];
            if r > 0 {
                mesh.faces.push([a + k, a + n, b + n]);
            }
            if r + 1 < ROWS {
                mesh.faces.push([a + k, b + n, b + k]);
            }
        }
    }
    mesh
}

/// A row of teeth on one arch. `down` is the way they grow.
fn teeth(front: f32, root: f32, down: f32, size: f32) -> Mesh {
    let widths = [8.0, 6.6, 7.4, 6.8, 6.8, 9.6, 9.4].map(|w| w * size);
    let (wide, deep) = (25.0 * size, 34.0 * size);
    let mut mesh = Mesh::default();
    let (mut turn, mut gone) = (0.0_f32, 0.0);
    for (i, w) in widths.into_iter().enumerate() {
        // Walk the arch to the middle of the next tooth.
        let goal = gone + 0.5 * w;
        gone += w;
        let mut way = goal - (gone - w);
        let mut half = 0.0_f32;
        if i > 0 {
            half = 0.5 * widths[i - 1];
        }
        way += half;
        while way > 0.0 {
            let step = way.min(0.5);
            turn += step / (wide * turn.cos()).hypot(deep * turn.sin());
            way -= step;
        }
        let tall = [9.6, 8.6, 9.8, 8.4, 8.0, 7.4, 7.0][i] * size;
        let thick = [5.6, 5.4, 6.8, 7.6, 8.0, 9.6, 9.6][i] * size;
        for side in [1.0, -1.0] {
            let at = v(
                side * wide * turn.sin(),
                root + down * 0.5 * tall,
                front - deep + deep * turn.cos(),
            );
            let out = v(side * turn.sin() / wide, 0.0, turn.cos() / deep);
            let yaw = Quat::from_rotation_y(out.x.atan2(out.z));
            mesh.join(tooth(at, 0.5 * v(0.97 * w, tall, thick), yaw));
        }
    }
    mesh
}

/// Holds a mesh `least` deep under a surface, which may differ from place to
/// place. What would stick out is pressed together rather than cut flat.
fn press(mesh: &mut Mesh, under: &Shell, least: impl Fn(Vec3) -> f32) {
    const SOFT: f32 = 2.6;
    let mut moved = false;
    for p in &mut mesh.points {
        let Some((depth, _)) = under.depth_within(*p, 44.0) else {
            continue;
        };
        let least = least(*p);
        if depth >= least + SOFT {
            continue;
        }
        let goal = least + SOFT * ((depth - least - SOFT) / SOFT).exp();
        for _ in 0..2 {
            if let Some((depth, out)) = under.depth(*p) {
                *p -= out * (goal - depth);
            }
        }
        moved = true;
    }
    if moved {
        let mut normals = vec![Vec3::ZERO; mesh.points.len()];
        for f in &mesh.faces {
            let [a, b, c] = f.map(|i| mesh.points[i as usize]);
            for &i in f {
                normals[i as usize] += (b - a).cross(c - a);
            }
        }
        for (n, new) in mesh.normals.iter_mut().zip(normals) {
            *n = new.normalize_or(*n);
        }
    }
}

impl Site<'_> {
    fn male(&self) -> bool {
        self.gender == CharacterGender::Male
    }

    /// Thickness of the bones against the woman's.
    fn size(&self) -> f32 {
        if self.male() {
            1.15
        } else {
            1.0
        }
    }

    fn joint(&self, name: &str) -> Vec3 {
        let bone = self.bones.iter().find(|b| b.name == name);
        bone.map_or(Vec3::ZERO, |b| b.head_rest * 1000.0)
    }

    fn tail(&self, name: &str) -> Vec3 {
        let bone = self.bones.iter().find(|b| b.name == name);
        bone.map_or(Vec3::ZERO, |b| b.tail_rest * 1000.0)
    }

    /// A place at a depth under the skin.
    fn under(&self, at: At, depth: f32) -> Vec3 {
        let (p, way, _) = self.chart.spot(at);
        let spot = self.skin.land(p, way);
        spot.map_or(p - way * depth, |s| s.at - s.out * depth)
    }

    /// Draws a point in until it lies that deep under the skin.
    fn sunk(&self, mut p: Vec3, depth: f32) -> Vec3 {
        for _ in 0..5 {
            match self.skin.depth(p) {
                Some((now, out)) if now < depth => p -= out * (depth - now),
                _ => break,
            }
        }
        p
    }

    /// The same on the way from the bone of a limb, which keeps a line of
    /// points straight.
    fn along(&self, limb: &Limb, t: f32, turn: f32, depth: f32) -> Vec3 {
        limb.find((t, turn)) - limb.way(turn) * depth
    }

    pub fn skeleton(&self) -> Vec<Part> {
        type Make<'a> = Box<dyn Fn() -> Vec<Part> + Send + Sync + 'a>;
        let jobs: Vec<Make> = vec![
            Box::new(|| self.cranium()),
            Box::new(|| self.jaw()),
            Box::new(|| self.spine()),
            Box::new(|| self.thorax()),
            Box::new(|| self.shoulder()),
            Box::new(|| self.arm()),
            Box::new(|| self.hand()),
            Box::new(|| self.pelvis()),
            Box::new(|| self.thigh()),
            Box::new(|| self.shin()),
            Box::new(|| self.foot()),
        ];
        let make = |job: &Make| {
            let mut parts = job();
            parts.iter_mut().for_each(|part| self.keep_inside(part));
            parts
        };
        let make = &make;
        let mut parts: Vec<Part> = std::thread::scope(|scope| {
            let work: Vec<_> = jobs
                .iter()
                .map(|job| scope.spawn(move || make(job)))
                .collect();
            work.into_iter()
                .flat_map(crate::blender_asset::joined)
                .collect()
        });
        let twins: Vec<Part> = parts.iter().filter_map(Part::twin).collect();
        parts.extend(twins);
        parts
    }

    /// Draws in whatever comes too close to the skin or stands out of the
    /// muscles.
    fn keep_inside(&self, part: &mut Part) {
        press(&mut part.mesh, self.skin, |_| 2.8);
        // Only two muscles lie on the skull, and none on the breastbone.
        let name = part.name.split([':', '.']).next().unwrap_or_default();
        if matches!(part.joint.as_str(), "Head" | "Jaw") || name == "Sternum" {
            return;
        }
        let crest = self.chart.trunk.level(990.0);
        let knee = self.joint("LowerLeg.L").y;
        press(&mut part.mesh, self.flesh, |p| match name {
            // Deep in the muscles, but for the knee and the crest of the hip.
            "Femur" => 7.5 - 6.0 * smoothstep01((knee + 80.0 - p.y) / 40.0),
            "Pelvis" | "PubicSymphysis" => 0.4 + 7.5 * smoothstep01((crest - p.y) / 24.0),
            // Tendons run over them.
            "Radius" | "Ulna" | "Metacarpals" => 1.8,
            _ => 0.4,
        });
    }

    /// Skull bones are made in millimetres of the head.
    fn onto_head(&self, mut mesh: Mesh) -> Mesh {
        let eye = v(0.0, self.chart.head.1, 0.0);
        for p in &mut mesh.points {
            *p += eye;
        }
        mesh
    }

    fn cranium(&self) -> Vec<Part> {
        let head = Head::new(self.gender);
        let k = if self.male() { 1.05 } else { 1.0 };
        let brow = if self.male() { 1.0 } else { 0.0 };
        let on = |x: f32, y: f32, z: f32, depth: f32| {
            let p = head.project(v(x, y, z) * k);
            p - head.distance(p).1.normalize_or(Vec3::Z) * depth
        };
        let mut added = Solid::default();
        let mut hollow = Solid::default();
        let mut dark = Solid::default();
        for s in [1.0, -1.0] {
            let on = |x: f32, y: f32, z: f32, depth: f32| on(s * x, y, z, depth);
            // Cheek bone and its bridge to the ear.
            added.add(
                0.0,
                Egg(
                    on(46.0, -20.0, 70.0, 13.5),
                    v(12.0, 8.5, 9.0) * k,
                    Quat::from_rotation_y(s * 0.8),
                ),
            );
            added.string(
                5.0,
                &[
                    (on(48.0, -19.0, 66.0, 13.0), 6.0 * k),
                    (on(62.0, -16.0, 44.0, 9.5), 4.2 * k),
                    (on(70.0, -13.0, 24.0, 8.6), 3.4 * k),
                    (on(72.0, -8.0, 0.0, 12.0), 4.2 * k),
                ],
            );
            // Outer rim of the socket.
            added.string(
                5.0,
                &[
                    (on(52.0, -14.0, 60.0, 11.0), 5.0 * k),
                    (on(56.0, 2.0, 58.0, 8.6), 4.2 * k),
                    (on(50.0, 15.0, 66.0, 8.6), 5.0 * k),
                ],
            );
            added.string(
                9.0,
                &[
                    (
                        on(9.0, 14.0, 90.0, 9.6 - 1.4 * brow),
                        (5.0 + 1.6 * brow) * k,
                    ),
                    (
                        on(28.0, 20.0, 86.0, 9.4 - 1.2 * brow),
                        (5.0 + 1.2 * brow) * k,
                    ),
                    (on(50.0, 14.0, 66.0, 9.0), 5.0 * k),
                ],
            );
            added.add(
                9.0,
                Egg(
                    on(60.0, -40.0, -10.0, 15.0),
                    v(8.5, 14.0, 11.0) * k,
                    Quat::from_rotation_x(0.3),
                ),
            );
            let socket = v(s * 32.0, 1.0, 74.0) * k;
            let turn = Quat::from_rotation_y(s * 0.36) * Quat::from_rotation_z(s * -0.16);
            hollow.add(0.0, Egg(socket, v(17.4, 15.0, 29.0) * k, turn));
            hollow.add(
                0.0,
                Egg(
                    on(80.0, 10.0, 34.0, -8.0),
                    v(12.0, 27.0, 23.0) * k,
                    Quat::IDENTITY,
                ),
            );
            hollow.add(
                2.0,
                Egg(
                    v(s * 5.0, -31.0, 88.0) * k,
                    v(6.4, 9.0, 19.0) * k,
                    Quat::IDENTITY,
                ),
            );
            // The knobs that rest on the first vertebra.
            added.add(
                8.0,
                Egg(
                    v(s * 12.0, -46.0, -9.0) * k,
                    v(8.0, 15.0, 11.0) * k,
                    Quat::IDENTITY,
                ),
            );
        }
        hollow.add(
            3.0,
            Egg(
                v(0.0, -21.0, 90.0) * k,
                v(5.4, 13.0, 18.0) * k,
                Quat::IDENTITY,
            ),
        );
        dark.add(
            0.0,
            Egg(
                v(0.0, -27.0, 68.0) * k,
                v(8.5, 14.0, 10.0) * k,
                Quat::IDENTITY,
            ),
        );
        // Bridge of the nose, and the ridge that carries the upper teeth.
        added.string(
            6.0,
            &[
                (v(0.0, 4.0, 80.0) * k, 7.0 * k),
                (v(0.0, -11.0, 91.0) * k, 4.2 * k),
            ],
        );
        for s in [1.0, -1.0] {
            let arch = [0.0_f32, 26.0, 52.0, 78.0].map(|deg| {
                let (sin, cos) = deg.to_radians().sin_cos();
                (v(s * 22.0 * sin, -46.0, 45.0 + 30.0 * cos) * k, 6.6 * k)
            });
            added.string(6.0, &arch);
        }
        // Lower edge of the skull from the nape to the teeth, and its breadth
        // below the cheeks.
        let floor = |z: f32| {
            curve(
                &[
                    (96.0, -47.0),
                    (52.0, -46.0),
                    (36.0, -41.0),
                    (18.0, -35.0),
                    (-6.0, -36.0),
                    (-34.0, -37.0),
                    (-60.0, -26.0),
                    (-82.0, -11.0),
                    (-104.0, 8.0),
                ],
                z,
            )
        };
        let breadth = |y: f32| {
            curve(
                &[
                    (20.0, 90.0),
                    (-6.0, 66.0),
                    (-20.0, 47.0),
                    (-34.0, 31.0),
                    (-52.0, 26.0),
                ],
                y,
            )
        };
        let soft = |a: f32, b: f32, seam: f32| {
            let h = (seam - (a - b).abs()).max(0.0);
            a.max(b) + h * h / (4.0 * seam)
        };
        let field = |p: Vec3| {
            let skin = self.head.at(p);
            let q = p / k;
            let vault = skin + 7.4;
            let face = smoothstep01((q.z - 8.0) / 18.0);
            let sides = (q.x.abs() - breadth(q.y)) * k * 0.8 - 40.0 * (1.0 - face);
            let shell = soft(
                soft(vault, (floor(q.z) - q.y) * 0.85 * k, 20.0),
                sides,
                10.0,
            );
            let bone = -soft(-shell, -added.distance(p), 8.0);
            let bone = soft(bone, -hollow.distance(p), 5.0);
            soft(bone, skin + 4.6, 3.0)
        };
        let reach = v(80.0, 0.0, 0.0) * k;
        let [lo, hi] = [
            v(0.0, -66.0, -112.0) * k - reach,
            v(0.0, 140.0, 104.0) * k + reach,
        ];
        let mut skull = mesh(&field, lo, hi, 3.2);
        // Night falls towards the bottom of the sockets.
        for (p, shade) in skull.points.iter().zip(&mut skull.shade) {
            let depth = -self.head.at(*p) - 13.0 * k;
            let front = smoothstep01((p.z / k - 30.0) / 16.0);
            // The vault has no hollows.
            let below = smoothstep01((50.0 - p.y / k) / 20.0);
            *shade = (*shade * below).max(front * smoothstep01(depth / (24.0 * k)));
        }
        skull.join(teeth(79.0 * k, -49.0 * k, -1.0, k));
        vec![
            Part::new("Cranium", BONE, "Head", self.onto_head(skull)),
            Part::new(
                "SkullCavities",
                DARK,
                "Head",
                self.onto_head(dark.mesh(3.4)),
            ),
        ]
    }

    fn jaw(&self) -> Vec<Part> {
        let head = Head::new(self.gender);
        let k = if self.male() { 1.05 } else { 1.0 };
        let mut jaw = Solid::default();
        // Never closer to the skin than it is thick, or the cheeks cut it.
        let sunk = |q: Vec3, depth: f32| {
            let (far, out) = head.distance(q);
            q - out.normalize_or(Vec3::Z) * (far + depth).max(0.0)
        };
        for s in [1.0, -1.0] {
            let p = |x: f32, y: f32, z: f32| v(s * x, y, z) * k;
            let side = |x: f32, y: f32, z: f32, depth: f32| sunk(p(x, y, z), depth * k);
            jaw.string(
                9.0,
                &[
                    (p(0.0, -84.0, 72.0), 7.6 * k),
                    (p(17.0, -84.0, 65.0), 6.6 * k),
                    (side(33.0, -78.0, 44.0, 12.0), 5.8 * k),
                    (side(44.0, -68.0, 22.0, 12.0), 5.6 * k),
                    (side(48.0, -57.0, 8.0, 12.0), 5.6 * k),
                ],
            );
            jaw.string(
                9.0,
                &[
                    (p(0.0, -71.0, 73.0), 5.2 * k),
                    (p(15.0, -70.5, 67.0), 5.4 * k),
                    (side(27.0, -68.0, 48.0, 12.0), 5.6 * k),
                    (side(40.0, -58.0, 26.0, 12.0), 5.2 * k),
                ],
            );
            let branch = [side(47.0, -57.0, 17.0, 11.0), side(50.0, -30.0, 14.0, 11.0)];
            jaw.add(8.0, Blade(branch, [13.5 * k, 12.5 * k], Vec3::X * 3.0));
            jaw.string(
                6.0,
                &[
                    (side(50.0, -34.0, 6.0, 11.5), 4.8 * k),
                    (side(51.0, -14.0, 3.0, 11.0), 4.8 * k),
                ],
            );
            jaw.string(
                6.0,
                &[
                    (side(50.0, -32.0, 21.0, 11.5), 4.4 * k),
                    (side(49.0, -13.0, 26.0, 13.0), 2.8 * k),
                ],
            );
        }
        let field = |p: Vec3| {
            let (bone, skin) = (jaw.distance(p), self.head.at(p) + 5.6);
            let h = (4.0 - (bone - skin).abs()).max(0.0);
            bone.max(skin) + h * h / 16.0
        };
        let [lo, hi] = [v(-64.0, -102.0, -10.0) * k, v(64.0, 0.0, 92.0) * k];
        let mut mesh = mesh(&field, lo, hi, 2.8);
        mesh.join(teeth(77.0 * k, -67.0 * k, 1.0, 0.95 * k));
        vec![Part::new("Mandible", BONE, "Jaw", self.onto_head(mesh))]
    }

    /// Joint of the back at a height.
    fn back_joint(&self, y: f32) -> &'static str {
        const LINE: [&str; 6] = ["Neck", "UpperChest", "Chest", "UpperSpine", "Spine", "Hips"];
        let joint = LINE.into_iter().find(|name| self.joint(name).y <= y);
        joint.unwrap_or("Hips")
    }

    /// Middle of the body of a vertebra from the first of the neck down to
    /// the last of the loin, in the height of the canon.
    const LEVELS: [f32; 24] = [
        1494.0, 1478.0, 1462.0, 1447.0, 1432.0, 1417.0, 1401.0, // neck
        1383.0, 1364.0, 1344.0, 1323.0, 1301.0, 1278.0, 1255.0, 1231.0, 1207.0, 1183.0, 1158.0,
        1133.0, // chest
        1107.0, 1081.0, 1054.0, 1027.0, 1000.0, // loin
    ];

    /// Vertebral body on the midline, and how far its spine reaches back.
    fn vertebra(&self, y: f32) -> (Vec3, f32) {
        // The furrow of the back lies right over the spines.
        let level = self.chart.trunk.level(y);
        let reach = curve(
            &[
                (1500.0, 34.0),
                (1420.0, 36.0),
                (1390.0, 45.0),
                (1200.0, 45.0),
                (1100.0, 48.0),
                (980.0, 50.0),
            ],
            y,
        );
        let furrow = |y: f32| {
            let (mut sum, mut total) = (0.0, 1e-6);
            for p in self
                .skin
                .points
                .iter()
                .filter(|p| p.x.abs() < 14.0 && p.z < -14.0)
            {
                let d = (p.y - y) / 24.0;
                let w = (-d * d - (p.x / 7.0).powi(2)).exp();
                sum += w * p.z;
                total += w;
            }
            sum / total
        };
        let size = self.size();
        let tip = furrow(level) + 7.5;
        (v(0.0, level, tip + reach * size), reach * size)
    }

    fn spine(&self) -> Vec<Part> {
        let k = self.size();
        let places: Vec<_> = Self::LEVELS.iter().map(|&y| self.vertebra(y)).collect();
        // The first ones follow the skull, not the hollow of the nape.
        let mut places: Vec<_> = places
            .iter()
            .enumerate()
            .map(|(i, &(p, reach))| {
                let share = smoothstep01((5.0 - i as f32) / 5.0);
                (p.with_z(p.z + (-7.0 - p.z) * share), reach)
            })
            .collect();
        for _ in 0..2 {
            let zs: Vec<f32> = places.iter().map(|p| p.0.z).collect();
            for i in 1..places.len() - 1 {
                places[i].0.z = 0.25 * (zs[i - 1] + zs[i + 1]) + 0.5 * zs[i];
            }
        }
        let last = places.len() - 1;
        let mut parts = Vec::new();
        for (i, &(at, reach)) in places.iter().enumerate() {
            let ahead = places[i.saturating_sub(1)].0 - places[(i + 1).min(last)].0;
            let up = ahead.normalize_or(Vec3::Y);
            let turn = Quat::from_rotation_arc(Vec3::Y, up);
            let p = |x: f32, y: f32, z: f32| at + turn * (v(x, y, z) * k);
            let gap = if i == last {
                places[i - 1].0.distance(at)
            } else {
                at.distance(places[i + 1].0)
            } / k;
            // Neck, chest and loin differ in bulk and in their processes.
            let t = i as f32;
            let half = v(
                curve(
                    &[
                        (0.0, 9.5),
                        (-6.0, 11.0),
                        (-8.0, 13.0),
                        (-18.0, 18.0),
                        (-19.0, 20.0),
                        (-23.0, 23.0),
                    ],
                    -t,
                ),
                0.5 * gap - curve(&[(0.0, 1.8), (-7.0, 2.4), (-19.0, 3.4), (-23.0, 4.0)], -t),
                curve(
                    &[
                        (0.0, 7.0),
                        (-6.0, 8.0),
                        (-8.0, 10.5),
                        (-19.0, 14.5),
                        (-23.0, 15.5),
                    ],
                    -t,
                ),
            );
            let mut bone = Solid::default();
            // A stout drum with a waist.
            let drum = |y: f32, r: f32| (p(0.0, y, 0.0), r * half.z * k);
            let wide = (half.x / half.z - 1.0) * half.z;
            for side in [-1.0, 0.0, 1.0] {
                let ends = [(-half.y, 0.98), (0.0, 0.90), (half.y, 0.98)];
                let shift = turn * v(side * wide * k, 0.0, 0.0);
                let line = ends.map(|(y, r)| {
                    let (q, r) = drum(y, r);
                    (q + shift, r)
                });
                bone.string(3.0, &line);
            }
            for end in [-1.0, 1.0] {
                let lid = v(3.0 * half.x, half.z, 3.0 * half.z) * k;
                bone.cut(
                    2.2,
                    Slab(p(0.0, end * (half.y + half.z), 0.0), lid, turn, 0.5),
                );
            }
            let (neck, chest) = (i < 7, (7..19).contains(&i));
            let arch = -half.z - 7.0;
            let wide = if neck {
                12.0
            } else if chest {
                11.0
            } else {
                14.0
            };
            let side = if neck {
                21.0
            } else if chest {
                30.0 - 0.7 * (t - 7.0)
            } else {
                37.0
            };
            for s in [1.0, -1.0] {
                bone.string(
                    4.0,
                    &[
                        (p(s * 0.6 * half.x, 1.0, -half.z + 1.0), 3.6 * k),
                        (p(s * wide, 0.0, arch), 4.0 * k),
                        (p(0.0, -1.0, arch - 9.0), 3.4 * k),
                    ],
                );
                let back = if chest {
                    arch - 7.0
                } else if neck {
                    arch + 5.0
                } else {
                    arch + 2.0
                };
                bone.string(
                    4.0,
                    &[
                        (p(s * wide, 0.0, arch), 3.8 * k),
                        (p(s * side, if chest { 2.0 } else { 0.0 }, back), 3.4 * k),
                    ],
                );
                bone.string(
                    3.0,
                    &[
                        (p(s * wide, 0.40 * gap, arch - 2.0), 3.6 * k),
                        (p(s * wide, -0.42 * gap, arch - 3.0), 3.4 * k),
                    ],
                );
            }
            let drop = if chest {
                17.0 - (t - 12.0).abs() * 1.6
            } else if neck {
                4.0
            } else {
                3.0
            };
            let tall = if chest {
                5.0
            } else if neck {
                3.6
            } else {
                9.0
            };
            let far = reach / k - if neck && i < 5 { 7.0 } else { 3.0 };
            bone.add(
                4.0,
                Blade(
                    [p(0.0, -1.0, arch - 8.0), p(0.0, -drop, -far)],
                    [tall * k, tall * k],
                    turn * Vec3::X * (tall / 3.5),
                ),
            );
            // The first carries the skull on a ring.
            let y = at.y;
            let name = format!("Vert_{:02}", last - i);
            parts.push(Part::new(
                &name,
                BONE,
                self.back_joint(y),
                bone.mesh(if neck { 3.0 } else { 3.6 }),
            ));
            // A disc below every one but the first, which turns on the second.
            if i > 0 {
                let mut disc = Solid::default();
                let middle = p(0.0, -0.5 * gap, 0.0);
                let rise = 0.5 * (gap - 2.0 * half.y) + 1.2;
                let wide = half.x - half.z;
                let edge = turn * v((wide + 0.3 * half.z) * k, 0.0, 0.0);
                let r = 0.60 * half.z * k;
                // Flat and round-edged like the drums above and below.
                let flat = turn * Vec3::Y * (r / (rise * k)).max(1.0);
                for z in [-0.36, 0.0, 0.36] {
                    let shift = turn * v(0.0, 0.0, z * half.z * k);
                    disc.add(
                        2.0,
                        Blade([middle - edge + shift, middle + edge + shift], [r; 2], flat),
                    );
                }
                let name = format!("Disc_{:02}", last - i);
                parts.push(Part::new(
                    &name,
                    GRISTLE,
                    self.back_joint(middle.y),
                    disc.mesh(3.6),
                ));
            }
        }
        parts
    }

    /// Ribs run around an oval that lies inside the muscles of the chest.
    fn thorax(&self) -> Vec<Part> {
        let k = self.size();
        let trunk = &self.chart.trunk;
        let breadth = if self.male() { 1.17 } else { 1.0 };
        /// Half width, height of the front end, and degrees where the bone
        /// ends, for each pair.
        const PAIRS: [(f32, f32, f32); 12] = [
            (56.0, 1348.0, 30.0),
            (77.0, 1324.0, 40.0),
            (93.0, 1298.0, 46.0),
            (104.0, 1271.0, 48.0),
            (111.0, 1244.0, 48.0),
            (115.0, 1217.0, 48.0),
            (116.0, 1190.0, 48.0),
            (114.0, 1160.0, 53.0),
            (110.0, 1140.0, 60.0),
            (105.0, 1121.0, 68.0),
            (98.0, 1108.0, 96.0),
            (88.0, 1108.0, 122.0),
        ];
        /// Where the gristle of a rib meets the breastbone.
        const JOINS: [f32; 7] = [1348.0, 1322.0, 1297.0, 1273.0, 1251.0, 1232.0, 1216.0];
        let front = |y: f32| self.under(Front(0.0, y), 11.0).z;
        let mut parts = Vec::new();
        let mut margin: Vec<Vec3> = Vec::new();
        for (i, &(half, low, end)) in PAIRS.iter().enumerate() {
            let (body, _) = self.vertebra(Self::LEVELS[7 + i]);
            let low = trunk.level(low);
            let half = half * breadth;
            // The arch of the lowest ribs no longer follows the breastbone.
            let ahead = front(PAIRS[i].1.max(1196.0));
            let back = body.z - 33.0 * k;
            let (middle, deep) = (0.5 * (ahead + back), 0.5 * (ahead - back));
            const STEPS: usize = 17;
            let mut line = vec![
                body + v(13.0, 2.0, -9.0) * k,
                body + v(27.0, 3.0, -21.0) * k,
            ];
            for s in 0..=STEPS {
                let share = s as f32 / STEPS as f32;
                let turn = (146.0 + (end - 146.0) * share).to_radians();
                let (sin, cos) = turn.sin_cos();
                let bend = |s: f32| s.signum() * s.abs().powf(0.86);
                let y = body.y + (low - body.y) * (0.12 * share + 0.88 * share.powf(1.15));
                line.push(v(half * bend(sin), y, middle + deep * bend(cos)));
            }
            for _ in 0..2 {
                self.tuck(&mut line, 9.8 * k);
            }
            let thick = |s: f32| (3.0 + 0.5 * s) * k;
            let tall = if i < 2 { 5.0 } else { 6.0 };
            let half_bar = |line: &[Vec3], tall: f32, thin: f32| {
                let last = line.len() - 1;
                let rows: Vec<_> = (0..=last)
                    .map(|j| {
                        let way = line[(j + 1).min(last)] - line[j.saturating_sub(1)];
                        let out = (line[j] - v(0.0, line[j].y, middle)).with_y(0.0);
                        let out = out
                            .reject_from(way.normalize_or(Vec3::Y))
                            .normalize_or(Vec3::X);
                        let up = way.cross(out).normalize_or(Vec3::Y);
                        let near = if j == 0 || j == last { 0.8 } else { 1.0 };
                        (line[j], up * tall * near, out * thin * near)
                    })
                    .collect();
                bar(&rows)
            };
            let mut pair = half_bar(&line, tall * k, thick(0.0));
            pair.join(pair.mirrored());
            let joint = self.back_joint(body.y);
            let name = format!("RibPair_{:02}", i + 1);
            parts.push(Part::new(&name, BONE, joint, pair));
            if i >= 10 {
                continue;
            }
            // Gristle carries the first seven to the breastbone, the others
            // join the one above.
            let from = line[line.len() - 1];
            let goal = if i < 7 {
                let y = trunk.level(JOINS[i]);
                v(
                    if i == 0 { 20.0 } else { 14.5 } * k,
                    y,
                    front(JOINS[i]) - 5.0,
                )
            } else {
                margin[margin.len() * 3 / 5]
            };
            let mut line: Vec<Vec3> = (0..=8)
                .map(|s| {
                    let t = s as f32 / 8.0;
                    let mut p = from.lerp(goal, t);
                    // It keeps to the slope of the rib before it turns up.
                    p.y -= (from.y - goal.y).abs().min(26.0) * 0.55 * (PI * t).sin() * (1.0 - t);
                    p.z += 5.0 * (PI * t).sin();
                    p
                })
                .collect();
            for _ in 0..2 {
                self.tuck(&mut line, 9.6 * k);
            }
            let mut pair = half_bar(&line, 0.92 * tall * k, thick(0.6));
            pair.join(pair.mirrored());
            let name = format!("Cartilage_{:02}", i + 1);
            parts.push(Part::new(&name, GRISTLE, joint, pair));
            margin = line;
        }
        let mut sternum = Solid::default();
        // It lies in a furrow between the muscles of a man.
        let lift = if self.male() { 5.2 } else { 0.0 };
        let p = |y: f32, depth: f32| self.under(Front(0.0, y), depth - lift);
        let plate = |a: Vec3, b: Vec3, ra: f32, rb: f32| {
            let flat = (b - a).cross(Vec3::X).normalize_or(Vec3::Z);
            Blade([a, b], [ra * k, rb * k], flat * (ra / 5.0))
        };
        sternum.add(0.0, plate(p(1342.0, 11.0), p(1322.0, 11.5), 21.0, 15.0));
        // Short pieces, for the chest curves.
        let body = [
            (1314.0, 13.5),
            (1300.0, 14.2),
            (1286.0, 15.0),
            (1272.0, 15.6),
            (1258.0, 16.0),
            (1244.0, 15.2),
            (1232.0, 14.0),
            (1221.0, 12.6),
        ];
        for pair in body.windows(2) {
            let [(a, ra), (b, rb)] = [pair[0], pair[1]];
            sternum.add(7.0, plate(p(a, 11.5), p(b, 11.5), ra, rb));
        }
        sternum.add(6.0, plate(p(1212.0, 12.0), p(1186.0, 13.0), 7.0, 4.0));
        parts.push(Part::new("Sternum", BONE, "Chest", sternum.mesh(3.2)));
        parts
    }

    /// Draws a line inside the muscles and keeps it smooth.
    fn tuck(&self, line: &mut [Vec3], least: f32) {
        let mut pull = vec![Vec3::ZERO; line.len()];
        for (p, pull) in line.iter().zip(&mut pull) {
            if let Some((depth, out)) = self.flesh.depth(*p) {
                *pull = -out * (least - depth).max(0.0);
            }
        }
        for _ in 0..2 {
            let old = pull.clone();
            for i in 1..line.len() - 1 {
                let near = 0.5 * (old[i - 1] + old[i + 1]);
                if near.length() > old[i].length() {
                    pull[i] = 0.4 * old[i] + 0.6 * near;
                }
            }
        }
        for (p, pull) in line.iter_mut().zip(pull) {
            *p += pull;
        }
    }

    fn shoulder(&self) -> Vec<Part> {
        let k = self.size();
        let shoulder = self.joint("UpperArm.L");
        // A place over the joint at a depth under the skin.
        let over = |x: f32, z: f32, goal: f32| {
            let mut p = shoulder + v(x, 26.0, z) * k;
            for _ in 0..5 {
                if let Some((depth, out)) = self.skin.depth(p) {
                    p.y += ((depth - goal) / out.y.max(0.4)).clamp(-12.0, 12.0);
                }
            }
            p
        };
        let mut collar = Solid::default();
        collar.string(
            5.0,
            &[
                (self.under(Front(13.0, 1355.0), 10.0), 7.2 * k),
                (self.under(Front(36.0, 1361.0), 8.4), 5.6 * k),
                (self.under(Front(66.0, 1364.0), 8.0), 5.0 * k),
                (self.under(Front(98.0, 1370.0), 9.0), 5.2 * k),
                (over(-6.0, 5.0, 11.0), 6.2 * k),
            ],
        );
        let inner = self.chart.arm.way(90.0);
        let socket = shoulder + inner * 25.0 * k + v(0.0, 0.0, -9.0);
        let deep = if self.male() { 22.0 } else { 20.0 };
        let low = self.under(Back(74.0, 1226.0), deep);
        let high = self.under(Back(58.0, 1352.0), deep);
        let edge = self.under(Back(66.0, 1300.0), deep - 1.0);
        let middle = (low + high + socket) / 3.0;
        let flat = (low - high).cross(socket - high).normalize_or(Vec3::NEG_Z);
        let mut blade = Solid::default();
        // A thin fan from the joint to the border along the spine.
        let border = [high, high.lerp(edge, 0.6), edge, edge.lerp(low, 0.5), low];
        for ray in 0..=8 {
            let end = along(&border, ray as f32 / 8.0);
            let way =
                along(&border, (ray as f32 + 0.5) / 8.0) - along(&border, (ray as f32 - 0.5) / 8.0);
            let flat = (end - socket).cross(way).normalize_or(flat);
            blade.add(5.0, Blade([socket, end], [11.0 * k, 9.0 * k], flat * 3.4));
        }
        blade
            // Thicker along both borders.
            .string(6.0, &[(low, 5.0 * k), (edge, 4.0 * k), (high, 4.4 * k)])
            .string(
                6.0,
                &[
                    (low, 5.0 * k),
                    (low.lerp(socket, 0.55), 5.0 * k),
                    (socket, 9.5 * k),
                ],
            )
            .add(
                6.0,
                Egg(socket, v(7.0, 17.0, 12.0) * k, Quat::from_rotation_z(-0.3)),
            );
        // The ridge stands on the blade and ends in a roof over the joint.
        let ridge = [
            (self.under(Back(62.0, 1330.0), 12.5), 4.0 * k),
            (self.under(Back(94.0, 1343.0), 11.5), 5.2 * k),
            (self.under(Back(120.0, 1356.0), 11.0), 6.2 * k),
            (over(7.0, -18.0, 11.0), 7.0 * k),
            (over(12.0, 0.0, 10.5), 6.4 * k),
        ];
        blade.string(6.0, &ridge);
        for &(at, r) in &ridge[..3] {
            let foot = at - flat * (at - middle).dot(flat);
            blade.add(6.0, Rod([at, foot.lerp(socket, 0.12)], [0.8 * r, r]));
        }
        // The beak in front of the joint.
        blade.string(
            5.0,
            &[
                (socket + v(-3.0, 15.0, 2.0) * k, 6.0 * k),
                (socket + v(-1.0, 20.0, 18.0) * k, 5.0 * k),
                (socket + v(8.0, 14.0, 30.0) * k, 4.4 * k),
            ],
        );
        vec![
            Part::new("Clavicle.L", BONE, "Clavicle.L", collar.mesh(3.0)),
            Part::new("Scapula.L", BONE, "Scapula.L", blade.mesh(3.0)),
        ]
    }

    fn arm(&self) -> Vec<Part> {
        let k = self.size();
        let (arm, fore) = (&self.chart.arm, &self.chart.forearm);
        let [shoulder, elbow] = ["UpperArm.L", "LowerArm.L"].map(|n| self.joint(n));
        let down = (elbow - shoulder).normalize_or(Vec3::NEG_Y);
        let long = elbow.distance(shoulder);
        let [front, inner] = [0.0, 90.0].map(|turn| arm.way(turn));
        let p =
            |t: f32, f: f32, i: f32| shoulder + down * (t * long) + front * f * k + inner * i * k;
        let mut upper = Solid::default();
        upper
            .add(0.0, ball(p(0.0, 0.0, 4.0), 20.5 * k))
            .add(
                6.0,
                Egg(
                    p(0.03, 2.0, -13.0),
                    v(11.0, 15.0, 13.0) * k,
                    Quat::from_rotation_arc(Vec3::Y, -down),
                ),
            )
            .add(5.0, ball(p(0.06, 13.0, 3.0), 7.5 * k))
            .string(
                10.0,
                &[
                    (p(0.06, 0.0, -2.0), 17.0 * k),
                    (p(0.20, 1.0, -2.0), 11.5 * k),
                    (p(0.45, 2.0, -2.0), 9.8 * k),
                    (p(0.70, 2.0, 0.0), 9.4 * k),
                    (p(0.80, 1.0, 0.0), 9.8 * k),
                ],
            )
            // Two pillars to the knobs above the elbow, a thin wall between.
            .add(
                8.0,
                Rod(
                    [p(0.79, 0.0, 3.0), p(0.945, -1.0, 21.0)],
                    [8.6 * k, 7.0 * k],
                ),
            )
            .add(
                8.0,
                Rod(
                    [p(0.79, 0.0, -3.0), p(0.95, 0.0, -18.0)],
                    [8.6 * k, 6.8 * k],
                ),
            )
            .add(
                8.0,
                Blade(
                    [p(0.91, 0.0, -7.0), p(0.91, 0.0, 9.0)],
                    [13.0 * k, 13.0 * k],
                    front * 2.0,
                ),
            )
            .add(6.0, ball(p(0.955, -2.0, 25.5), 6.6 * k))
            .add(6.0, ball(p(0.96, 0.0, -21.0), 6.2 * k))
            .string(
                5.0,
                &[
                    (p(0.99, 2.0, 16.0), 9.4 * k),
                    (p(0.99, 2.0, 5.0), 7.4 * k),
                    (p(0.985, 3.0, -13.0), 9.0 * k),
                ],
            )
            .cut(
                4.0,
                Egg(p(0.935, -15.0, 3.0), v(8.0, 8.0, 8.0) * k, Quat::IDENTITY),
            );
        // The ulna runs along the edge of the forearm from the point of the
        // elbow, the radius turns over it to the side of the thumb.
        let at = |t: f32, turn: f32, depth: f32| self.along(fore, t, turn, depth);
        let near = |f: f32, d: f32, i: f32| elbow + (front * f + down * d + inner * i) * k;
        let mut ulna = Solid::default();
        ulna.string(
            8.0,
            &[
                (near(-14.0, -8.0, 1.0), 7.4 * k),
                (near(-14.5, 5.0, 2.0), 8.6 * k),
                (near(-10.0, 20.0, 3.0), 9.0 * k),
                (at(0.17, 173.0, 13.0 * k), 7.2 * k),
                (at(0.34, 178.0, 11.5 * k), 6.2 * k),
                (at(0.60, -178.0, 10.5 * k), 5.4 * k),
                (at(0.84, -168.0, 9.6 * k), 4.9 * k),
                (at(0.945, -156.0, 9.4 * k), 7.0 * k),
            ],
        )
        // The beak that holds the roller of the upper arm from the front.
        .add(
            7.0,
            Rod(
                [near(-5.0, 21.0, 3.0), near(6.0, 15.0, 5.0)],
                [8.4 * k, 5.4 * k],
            ),
        )
        .string(
            3.0,
            &[
                (at(0.95, -152.0, 7.6), 3.8 * k),
                (at(0.995, -148.0, 7.4), 2.8 * k),
            ],
        );
        let mut radius = Solid::default();
        radius
            .add(
                0.0,
                Rod(
                    [at(0.035, -82.0, 20.0 * k), at(0.06, -80.0, 19.5 * k)],
                    [9.6 * k, 9.2 * k],
                ),
            )
            .string(
                6.0,
                &[
                    (at(0.06, -80.0, 19.5 * k), 7.0 * k),
                    (at(0.14, -62.0, 21.0 * k), 6.4 * k),
                    (at(0.34, -44.0, 17.0 * k), 6.6 * k),
                    (at(0.60, -34.0, 13.5 * k), 6.2 * k),
                    (at(0.82, -28.0, 12.5 * k), 6.8 * k),
                    (at(0.94, -30.0, 14.0 * k), 8.6 * k),
                ],
            )
            .add(
                8.0,
                Rod(
                    [at(0.95, -8.0, 13.5 * k), at(0.95, -54.0, 14.5 * k)],
                    [9.4 * k, 9.0 * k],
                ),
            )
            .add(
                4.0,
                Rod(
                    [at(0.96, 0.0, 10.0 * k), at(0.995, 4.0, 9.0 * k)],
                    [5.6 * k, 4.2 * k],
                ),
            );
        vec![
            Part::new("Humerus.L", BONE, "UpperArm.L", upper.mesh(4.0)),
            Part::new("Ulna.L", BONE, "LowerArm.L", ulna.mesh(3.4)),
            Part::new("Radius.L", BONE, "ForearmTwist.L", radius.mesh(3.4)),
        ]
    }

    fn hand(&self) -> Vec<Part> {
        let k = if self.male() { 1.18 } else { 1.0 };
        const ROWS: [&str; 4] = ["Index", "Middle", "Ring", "Little"];
        let wrist = self.joint("Hand.L");
        let bases = ROWS.map(|n| self.joint(&format!("Metacarpal_{n}.L")));
        let heads = ROWS.map(|n| self.joint(&format!("{n}_01.L")));
        let along = (0.25 * heads.iter().sum::<Vec3>() - wrist).normalize_or(Vec3::NEG_Y);
        let across = (heads[3] - heads[0])
            .reject_from(along)
            .normalize_or(Vec3::NEG_Z);
        let back = along.cross(across).normalize_or(Vec3::X);
        let back = if back.x < 0.0 { -back } else { back };
        // Eight pebbles in two rows, then the bones of the palm.
        let mut palm = Solid::default();
        for (way, wide) in [(6.0, 9.0), (17.0, 9.8)] {
            for i in 0..4 {
                let side = (i as f32 - 1.5) * wide;
                let bow = 2.6 * (1.0 - (side / 15.0).powi(2));
                let at = wrist + (along * way + across * side + back * bow) * k;
                palm.add(
                    1.8,
                    Egg(
                        at,
                        v(5.7, 6.4, 5.7) * k,
                        Quat::from_rotation_arc(Vec3::Y, along),
                    ),
                );
            }
        }
        for (i, (&base, &head)) in bases.iter().zip(&heads).enumerate() {
            let side = (i as f32 - 1.5) * 9.4;
            let from = wrist + (along * 27.0 + across * side + back * 1.6) * k;
            let from = from.lerp(base, 0.15);
            let to = head - (head - from).normalize_or(along) * 3.0 * k;
            let thin = [1.05, 1.0, 0.92, 0.88][i] * k;
            palm.string(
                3.0,
                &[
                    (from, 5.6 * thin),
                    (from.lerp(to, 0.22), 4.3 * thin),
                    (from.lerp(to, 0.62), 3.8 * thin),
                    (from.lerp(to, 0.86), 4.6 * thin),
                    (to, 5.6 * thin),
                ],
            );
        }
        let mut parts = vec![Part::new("Metacarpals.L", BONE, "Hand.L", palm.mesh(2.5))];
        for (finger, thick) in [
            ("Index", 1.0),
            ("Middle", 1.03),
            ("Ring", 0.97),
            ("Little", 0.86),
            ("Thumb", 1.2),
        ] {
            for part in 1..=3 {
                let name = format!("{finger}_{part:02}.L");
                let (mut from, to) = (self.joint(&name), self.tail(&name));
                if name.starts_with("Thumb_01") {
                    // The bone starts at the wrist, closer than its joint.
                    from = from.lerp(wrist + along * 14.0 * k - across * 13.0 * k, 0.62);
                }
                let way = (to - from).normalize_or(along);
                let r = thick * k * [1.0, 0.88, 0.76][part - 1];
                let mut bone = Solid::default();
                let (a, b) = (from + way * 2.6 * k, to - way * 2.4 * k);
                if part == 3 {
                    // The last one ends in a small spade inside the tip.
                    let b = a.lerp(b, 0.86);
                    bone.string(
                        2.0,
                        &[
                            (a, 5.0 * r),
                            (a.lerp(b, 0.45), 3.6 * r),
                            (a.lerp(b, 0.85), 3.0 * r),
                            (b, 3.6 * r),
                        ],
                    );
                } else {
                    bone.string(
                        2.0,
                        &[
                            (a, 5.3 * r),
                            (a.lerp(b, 0.28), 4.2 * r),
                            (a.lerp(b, 0.66), 3.6 * r),
                            (b, 4.6 * r),
                        ],
                    );
                }
                parts.push(Part::new(&name, BONE, &name, bone.mesh(1.9)));
            }
        }
        parts
    }

    fn pelvis(&self) -> Vec<Part> {
        let k = if self.male() { 1.08 } else { 1.0 };
        let hip = self.joint("UpperLeg.L");
        let level = |y: f32| self.chart.trunk.level(y);
        let p = |x: f32, y: f32, z: f32| v(x * k, level(y), z);
        // The cup faces out, forward and down.
        let cup = hip + v(-13.0, 4.0, -3.0) * k;
        let rise = if self.male() { 12.0 } else { 0.0 };
        // Skin draws close to both when a thigh is lifted, more so on a man.
        let (sit, fore) = if self.male() {
            (49.0, 30.0)
        } else {
            (62.0, 34.0)
        };
        let crest = [
            (self.under(Front(114.0, 1010.0 + 1.6 * rise), 14.0), 7.0),
            (self.under(Side(1026.0 + rise, 62.0), 20.0), 6.2),
            (self.under(Side(1036.0 + rise, 88.0), 20.0), 6.6),
            (self.under(Side(1034.0 + rise, 116.0), 20.0), 6.6),
            (self.under(Side(1026.0 + rise, 140.0), 17.0), 6.6),
            (self.under(Back(38.0, 1003.0 + 0.5 * rise), 12.0), 8.0),
        ];
        let mut bone = Solid::default();
        let (loin, _) = self.vertebra(1000.0);
        let brim = v(0.0, level(969.0), loin.z - 12.0 * k);
        for s in [1.0, -1.0] {
            let m = |q: Vec3| v(s * q.x, q.y, q.z);
            let cup = m(cup);
            let line: Vec<_> = crest.iter().map(|&(q, r)| (m(q), r * k)).collect();
            bone.string(6.0, &line);
            // The wing spreads from over the cup to the crest.
            let root = cup + v(-2.0 * s, 24.0, -6.0) * k;
            let rim: Vec<Vec3> = line.iter().map(|p| p.0).collect();
            for ray in 0..=11 {
                let t = 0.05 + 0.92 * ray as f32 / 11.0;
                let end = along(&rim, t);
                let next = along(&rim, t + 0.04) - along(&rim, t - 0.04);
                let flat = (end - root).cross(next).normalize_or(Vec3::X);
                let wide = 12.0 - 5.0 * (2.0 * t - 1.0).powi(4);
                bone.add(7.0, Blade([root, end], [15.0 * k, wide * k], flat * 2.9));
            }
            // Its front edge has a second knob over the cup.
            bone.add(
                12.0,
                ball(root.lerp(rim[0], 0.36) + v(0.0, 0.0, 10.0) * k, 7.4 * k),
            );
            bone.add(10.0, ball(cup, 26.0 * k));
            // Pubic bone in front, sitting bone behind, a gap between them.
            let front = m(p(15.0, 893.0 + 1.5 * rise, fore));
            let seat = m(v(56.0 * k, hip.y - sit * k, -30.0));
            let low = |t: f32| front.y + (seat.y - front.y) * t;
            bone.string(
                9.0,
                &[
                    (cup + v(-9.0 * s, 4.0, 14.0) * k, 11.0 * k),
                    (m(p(46.0, 906.0 + 1.2 * rise, fore - 2.0)), 7.4 * k),
                    (front, 9.0 * k),
                ],
            );
            bone.string(
                8.0,
                &[
                    (front, 8.6 * k),
                    (m(v(20.0 * k, low(0.42), fore - 7.0)), 6.4 * k),
                    (m(v(39.0 * k, low(0.92), 0.0)), 6.4 * k),
                    (seat, 11.0 * k),
                ],
            );
            bone.string(
                10.0,
                &[
                    (cup + v(-6.0 * s, -10.0, -14.0) * k, 14.0 * k),
                    (seat + v(2.0 * s, 24.0, -2.0) * k, 11.0 * k),
                    (seat, 13.0 * k),
                ],
            );
            // To the side of the sacrum.
            let back = m(crest[5].0);
            bone.string(
                10.0,
                &[
                    (root, 13.0 * k),
                    (back.lerp(root, 0.35) + v(0.0, -8.0, 0.0), 12.0 * k),
                    (back + v(0.0, -14.0, 6.0) * k, 10.0 * k),
                ],
            );
        }
        // Five vertebrae grown into one wedge, hollow in front. Height, depth
        // in the middle and at the sides, half the breadth, thickness.
        const ROWS: [[f32; 5]; 5] = [
            [2.0, 0.0, -14.0, 44.0, 12.5],
            [-19.0, -10.0, -20.0, 36.0, 10.0],
            [-38.0, -17.0, -24.0, 26.0, 8.8],
            [-55.0, -19.0, -23.0, 17.0, 7.6],
            [-70.0, -16.0, -18.0, 10.0, 6.4],
        ];
        for row in 0..2 * ROWS.len() - 1 {
            // A thinner row in every gap keeps the seams between them low.
            let [a, b] = [ROWS[row / 2], ROWS[row.div_ceil(2)]];
            let [y, middle, side, half, r] = std::array::from_fn(|i| 0.5 * (a[i] + b[i]));
            let r = if row % 2 == 0 { r } else { 0.92 * r };
            // Its lower half is hidden between the muscles of the seat.
            let deep = r + 4.0 + 8.0 * smoothstep01((-y - 16.0) / 30.0);
            let at = |x: f32, z: f32| self.sunk(brim + v(x, y, z) * k, deep * k);
            let near = middle + 0.3 * (side - middle);
            bone.string(
                5.0,
                &[
                    (at(-half, side), 0.9 * r * k),
                    (at(-0.5 * half, near), r * k),
                    (at(0.0, middle), r * k),
                    (at(0.5 * half, near), r * k),
                    (at(half, side), 0.9 * r * k),
                ],
            );
        }
        let tail = [(-70.0, -16.0, 6.0), (-84.0, -10.0, 5.0), (-97.0, 0.0, 3.8)];
        bone.string(
            6.0,
            &tail.map(|(y, z, r)| (self.sunk(brim + v(0.0, y, z) * k, (r + 13.0) * k), r * k)),
        );
        for (i, rows) in ROWS.windows(2).enumerate() {
            let [y, z, r] = [0, 1, 4].map(|k| 0.5 * (rows[0][k] + rows[1][k]));
            let size = 5.2 - 0.5 * i as f32;
            bone.add(
                4.0,
                ball(
                    brim + v(0.0, rows[0][0], rows[0][1] - rows[0][4] - 1.0) * k,
                    size * k,
                ),
            );
            for (s, face) in [(1.0, 0.7), (-1.0, 0.7), (1.0, -0.9), (-1.0, -0.9)] {
                let at = v(s * (18.0 - 2.6 * i as f32), y, z + face * r);
                bone.cut(2.0, ball(brim + at * k, (4.6 - 0.4 * i as f32) * k));
            }
        }
        for s in [1.0, -1.0] {
            bone.cut(6.0, ball(v(s * hip.x, hip.y, hip.z), 24.6 * k));
        }
        let mut pad = Solid::default();
        pad.add(
            0.0,
            Slab(
                p(0.0, 889.0 + 1.5 * rise, fore - 1.0),
                v(8.0, 14.0, 8.5) * k,
                Quat::IDENTITY,
                5.0,
            ),
        );
        vec![
            Part::new("Pelvis", BONE, "Hips", bone.mesh(3.4)),
            Part::new("PubicSymphysis", GRISTLE, "Hips", pad.mesh(3.4)),
        ]
    }

    fn thigh(&self) -> Vec<Part> {
        let k = self.size();
        let limb = &self.chart.thigh;
        let (hip, knee) = (self.joint("UpperLeg.L"), self.joint("LowerLeg.L"));
        let along = |t: f32, x: f32, z: f32| hip.lerp(knee, t) + v(x, 0.0, z) * k;
        let hump = self.under(Side(907.0, 96.0), 22.0);
        let hump = hump
            .with_x(hump.x.min(hip.x + 46.0 * k))
            .with_y(hip.y - 17.0 * k);
        let mut bone = Solid::default();
        bone.add(0.0, ball(hip, 22.0 * k))
            .add(7.0, Rod([hip, hump.lerp(hip, 0.25)], [13.0 * k, 13.5 * k]))
            .add(
                8.0,
                Egg(
                    hump + v(-3.0, -4.0, -4.0) * k,
                    v(12.0, 20.0, 15.0) * k,
                    Quat::IDENTITY,
                ),
            )
            .add(8.0, ball(along(0.125, 18.0, -11.0), 8.0 * k))
            .string(
                14.0,
                &[
                    (hump + v(-9.0, -18.0, 0.0) * k, 16.0 * k),
                    (along(0.26, 14.0, 6.0), 12.8 * k),
                    (along(0.50, 9.0, 11.0), 12.0 * k),
                    (along(0.74, 4.0, 8.0), 13.0 * k),
                    (along(0.88, 1.0, 2.0), 17.0 * k),
                ],
            )
            .add(
                12.0,
                Blade(
                    [along(0.93, -17.0, 0.0), along(0.93, 18.0, 0.0)],
                    [19.0 * k, 19.0 * k],
                    Vec3::Z * 1.15,
                ),
            )
            .add(
                8.0,
                Egg(
                    along(0.972, -20.0, -5.0),
                    v(13.5, 18.0, 29.0) * k,
                    Quat::IDENTITY,
                ),
            )
            .add(
                8.0,
                Egg(
                    along(0.970, 21.0, -4.0),
                    v(13.5, 17.0, 29.0) * k,
                    Quat::IDENTITY,
                ),
            )
            .add(
                8.0,
                Rod(
                    [along(0.952, -12.0, 22.0), along(0.952, 13.0, 24.0)],
                    [10.0 * k, 11.0 * k],
                ),
            )
            .cut(
                8.0,
                Rod(
                    [along(0.99, 0.0, -34.0), along(1.03, 0.0, -10.0)],
                    [10.0 * k, 9.0 * k],
                ),
            );
        let cap = self.along(limb, 0.975, 0.0, 19.0 * k);
        let mut patella = Solid::default();
        patella
            .add(
                0.0,
                Egg(
                    cap + v(0.0, 3.0, 0.0),
                    v(20.0, 19.0, 11.0) * k,
                    Quat::IDENTITY,
                ),
            )
            .add(
                9.0,
                Egg(
                    cap + v(0.0, -14.0, -1.0) * k,
                    v(9.0, 11.0, 6.5) * k,
                    Quat::IDENTITY,
                ),
            );
        vec![
            Part::new("Femur.L", BONE, "UpperLeg.L", bone.mesh(5.0)),
            Part::new("Patella.L", BONE, "UpperLeg.L", patella.mesh(3.4)),
        ]
    }

    fn shin(&self) -> Vec<Part> {
        let k = self.size();
        let limb = &self.chart.shin;
        let (knee, ankle) = (self.joint("LowerLeg.L"), self.joint("Foot.L"));
        let at = |t: f32, turn: f32, depth: f32| self.along(limb, t, turn, depth);
        let mut tibia = Solid::default();
        tibia
            .add(
                0.0,
                Egg(
                    knee + v(-17.0, -21.0, -3.0) * k,
                    v(20.0, 12.0, 26.0) * k,
                    Quat::IDENTITY,
                ),
            )
            .add(
                10.0,
                Egg(
                    knee + v(17.0, -21.0, -4.0) * k,
                    v(20.0, 12.0, 25.0) * k,
                    Quat::IDENTITY,
                ),
            )
            .add(
                16.0,
                Rod(
                    [
                        knee + v(0.0, -30.0, -2.0) * k,
                        knee + v(-1.0, -62.0, 2.0) * k,
                    ],
                    [21.0 * k, 15.0 * k],
                ),
            )
            .add(
                16.0,
                Egg(
                    at(0.105, 0.0, 15.0 * k),
                    v(10.0, 15.0, 9.0) * k,
                    Quat::IDENTITY,
                ),
            )
            // A sharp edge in front and a broad back.
            .string(
                12.0,
                &[
                    (at(0.13, 2.0, 12.5 * k), 7.0 * k),
                    (at(0.32, 8.0, 11.5 * k), 6.0 * k),
                    (at(0.55, 12.0, 11.5 * k), 6.0 * k),
                    (at(0.78, 20.0, 13.0 * k), 7.5 * k),
                ],
            )
            .string(
                12.0,
                &[
                    (at(0.13, 40.0, 25.0 * k), 12.0 * k),
                    (at(0.32, 40.0, 22.0 * k), 9.6 * k),
                    (at(0.55, 44.0, 19.5 * k), 8.8 * k),
                    (at(0.78, 46.0, 18.5 * k), 9.2 * k),
                    (ankle + v(-1.0, 30.0, 1.0) * k, 14.0 * k),
                ],
            )
            .add(
                9.0,
                Slab(
                    ankle + v(1.0, 17.0, 1.0) * k,
                    v(19.0, 9.0, 16.0) * k,
                    Quat::IDENTITY,
                    7.0 * k,
                ),
            )
            .add(
                7.0,
                Rod(
                    [at(0.93, 84.0, 13.0 * k), at(0.985, 86.0, 10.5 * k)],
                    [9.0 * k, 6.6 * k],
                ),
            );
        let mut fibula = Solid::default();
        fibula.string(
            6.0,
            &[
                (at(0.065, -112.0, 15.0 * k), 9.0 * k),
                (at(0.12, -116.0, 21.0 * k), 6.4 * k),
                (at(0.34, -112.0, 24.0 * k), 5.4 * k),
                (at(0.62, -110.0, 17.0 * k), 5.4 * k),
                (at(0.84, -104.0, 10.5 * k), 6.0 * k),
                (at(0.95, -98.0, 10.0 * k), 7.8 * k),
                (at(1.01, -98.0, 9.0 * k), 6.4 * k),
            ],
        );
        vec![
            Part::new("Tibia.L", BONE, "LowerLeg.L", tibia.mesh(4.4)),
            Part::new("Fibula.L", BONE, "LowerLeg.L", fibula.mesh(3.6)),
        ]
    }

    fn foot(&self) -> Vec<Part> {
        let male = self.male();
        let k = if male { 1.10 } else { 1.0 };
        let (ankle, ball_of) = (self.joint("Foot.L"), self.joint("Toes.L"));
        let (mut bone, mut toes) = (Solid::default(), Solid::default());
        let q = |x: f32, y: f32, z: f32| ankle + v(x, y, z) * k;
        bone.add(
            0.0,
            Egg(
                q(0.0, -5.0, 1.0),
                v(13.5, 15.0, 21.0) * k,
                Quat::from_rotation_x(0.2),
            ),
        )
        .add(
            6.0,
            Rod(
                [q(-1.0, -7.0, 10.0), q(-4.0, -7.0, 23.0)],
                [12.0 * k, 11.5 * k],
            ),
        );
        // The knob of the heel stands a way inside the pad under it.
        let back = self.sunk(self.tail("Heel.L") + v(1.0, 17.0, 10.0) * k, 20.0 * k);
        bone.add(3.0, Rod([back, q(3.0, -29.0, 2.0)], [13.5 * k, 12.5 * k]))
            .add(
                5.0,
                Egg(
                    back + v(0.0, -1.0, -3.0) * k,
                    v(12.5, 16.0, 12.0) * k,
                    Quat::from_rotation_x(-0.2),
                ),
            )
            .add(
                4.0,
                Rod(
                    [q(-3.0, -25.0, 8.0), q(-13.0, -23.0, 9.0)],
                    [7.0 * k, 4.6 * k],
                ),
            )
            .add(
                4.0,
                Rod(
                    [q(8.0, -32.0, 10.0), q(15.0, -38.0, 36.0)],
                    [11.0 * k, 10.0 * k],
                ),
            )
            // Small bones fill the instep.
            .add(
                2.4,
                Egg(
                    q(-7.0, -10.0, 38.0),
                    v(14.0, 11.5, 7.5) * k,
                    Quat::from_rotation_x(0.4),
                ),
            )
            .add(
                2.4,
                Egg(
                    q(-13.0, -20.0, 52.0),
                    v(9.0, 11.0, 10.0) * k,
                    Quat::from_rotation_x(0.35),
                ),
            )
            .add(
                2.4,
                Egg(
                    q(1.0, -18.0, 51.0),
                    v(6.6, 10.0, 9.4) * k,
                    Quat::from_rotation_x(0.35),
                ),
            )
            .add(
                2.4,
                Egg(
                    q(12.0, -23.0, 50.0),
                    v(6.6, 10.0, 9.4) * k,
                    Quat::from_rotation_x(0.35),
                ),
            );
        // Knuckles and tips of the toes, from the big one.
        let rays: [(Vec3, Vec3); 5] = if male {
            [
                (v(-37.0, 14.0, 2.0), v(-36.0, 13.0, 50.0)),
                (v(-15.0, 14.0, 8.0), v(-14.0, 12.0, 48.0)),
                (v(2.0, 12.0, 4.0), v(2.0, 10.4, 41.0)),
                (v(16.0, 10.0, -4.0), v(16.4, 9.0, 29.0)),
                (v(30.0, 10.0, -16.0), v(29.0, 8.6, 14.0)),
            ]
        } else {
            [
                (v(-31.0, 13.0, 0.0), v(-27.0, 10.0, 43.0)),
                (v(-12.0, 12.0, 6.0), v(-10.0, 8.5, 42.0)),
                (v(2.0, 11.5, 2.0), v(4.0, 8.0, 34.0)),
                (v(15.0, 10.5, -6.0), v(18.0, 7.5, 22.0)),
                (v(26.0, 9.6, -17.0), v(27.0, 7.5, 5.0)),
            ]
        };
        let toe = |p: Vec3| v(ball_of.x + p.x, p.y, ball_of.z + p.z);
        let roots = [
            q(-14.0, -25.0, 63.0),
            q(0.0, -23.0, 61.0),
            q(10.0, -28.0, 59.0),
            q(18.0, -36.0, 54.0),
            q(25.0, -42.0, 47.0),
        ];
        for (i, (&(knuckle, tip), root)) in rays.iter().zip(roots).enumerate() {
            let (knuckle, tip) = (toe(knuckle), toe(tip));
            let r = if i == 0 { 1.6 } else { 1.0 } * k;
            let near = root.lerp(knuckle, 0.95);
            bone.string(
                3.0,
                &[
                    (root, 5.6 * r.min(1.4)),
                    (root.lerp(near, 0.35), 3.8 * r),
                    (root.lerp(near, 0.75), 3.7 * r),
                    (near, 5.2 * r),
                ],
            );
            let line = |t: f32| knuckle.lerp(tip, t) + Vec3::Y * 3.0 * (PI * t).sin();
            let joints: &[(f32, f32)] = if i == 0 {
                &[
                    (0.10, 4.6),
                    (0.32, 3.3),
                    (0.52, 4.2),
                    (0.62, 4.1),
                    (0.80, 3.2),
                    (0.94, 3.4),
                ]
            } else {
                &[
                    (0.12, 4.2),
                    (0.30, 2.9),
                    (0.47, 3.6),
                    (0.58, 3.5),
                    (0.72, 3.4),
                    (0.82, 3.2),
                    (0.96, 2.6),
                ]
            };
            let points: Vec<_> = joints
                .iter()
                .map(|&(t, thick)| (line(t), thick * r.min(1.45)))
                .collect();
            toes.string(1.5, &points);
        }
        vec![
            Part::new("FootBones.L", BONE, "Foot.L", bone.mesh(3.0)),
            Part::new("ToeBones.L", BONE, "Toes.L", toes.mesh(2.4)),
        ]
    }
}

impl Part {
    fn new(name: &str, material: u8, joint: &str, mesh: Mesh) -> Self {
        Self {
            name: format!("{name}:{material}"),
            material,
            joint: joint.to_owned(),
            mesh,
        }
    }

    /// The same bone on the right, if there is one.
    fn twin(&self) -> Option<Self> {
        let name = self
            .name
            .contains(".L:")
            .then(|| self.name.replace(".L:", ".R:"))?;
        Some(Self {
            name,
            material: self.material,
            joint: self.joint.replace(".L", ".R"),
            mesh: self.mesh.mirrored(),
        })
    }
}
