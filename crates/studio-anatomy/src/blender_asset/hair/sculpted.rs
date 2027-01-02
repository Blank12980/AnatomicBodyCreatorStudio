//! The hair of the illustrated characters: a sweeping fringe, long tresses at
//! the front and two tails, gathered under the ribbons of the hat.
use super::super::couture::Tile;
use super::super::{smoothstep01, Vec3};
use super::locks::{Clump, Cut, Hold};
use super::Zone;
use std::f32::consts::TAU;

/// Where the gathered hair leaves the head, in millimetres from the crown.
pub(in crate::blender_asset) const TIE: Vec3 = Vec3::new(82.0, -20.0, -62.0);

/// A point on the hair volume above the face, at a given width and height.
fn front(x: f32, y: f32, lift: f32) -> Vec3 {
    let r = Vec3::new(98.0, 116.0, 105.0) + Vec3::splat(lift);
    let up = (y.max(0.0) / r.y).min(0.995);
    let side = (x / r.x).clamp(-0.98, 0.98);
    let z = r.z * (1.0 - (up * up + side * side).min(0.985)).sqrt();
    Vec3::new(x, y, z - 0.0036 * (y - 10.0).min(0.0).powi(2))
}

/// A point on the back of the head: angle from the face and from the crown.
fn back(yaw: f32, polar: f32, lift: f32) -> Vec3 {
    let (sin, cos) = yaw.to_radians().sin_cos();
    let (r, up) = polar.to_radians().sin_cos();
    Vec3::new(
        (95.0 + lift) * sin * r,
        (112.0 + lift) * up,
        (108.0 + lift) * cos * r - 2.0,
    )
}

impl Cut {
    fn painted_scalp(&mut self) {
        self.sheet(12, 48, |j, k| {
            let (t, u) = (j as f32 / 12.0, k as f32 / 48.0);
            let (s, c) = (TAU * u).sin_cos();
            let limit = 0.92 + 1.12 * smoothstep01((1.0 - c) / 1.36);
            let (r, y) = (0.002 + t * limit).sin_cos();
            let p = Vec3::new(92.0 * s * r, 110.0 * y, 107.0 * c * r - 1.5);
            (p, Tile::Cap.uv(u, t), 0.86)
        });
    }

    /// Short hair from ear to ear below the gathered sections: one smooth
    /// shell with a thickness, cut into soft points along the hairline.
    fn nape(&mut self) {
        const COLS: u32 = 96;
        const ROWS: u32 = 10;
        const REACH: f32 = 118.0;
        const HAIRLINE: [(f32, f32); 6] = [
            (0.0, -90.0),
            (25.0, -84.0),
            (50.0, -72.0),
            (75.0, -52.0),
            (95.0, -34.0),
            (REACH, -22.0),
        ];
        let hairline = |a: f32| {
            let k = HAIRLINE
                .windows(2)
                .position(|w| a <= w[1].0)
                .unwrap_or(HAIRLINE.len() - 2);
            let [(a0, y0), (a1, y1)] = [HAIRLINE[k], HAIRLINE[k + 1]];
            y0 + (y1 - y0) * ((a - a0) / (a1 - a0)).clamp(0.0, 1.0)
        };
        // Down the outside, around the cut edge and up the inside.
        self.sheet(2 * ROWS + 1, COLS, |j, i| {
            let inside = j > ROWS;
            let t = if inside { 2 * ROWS + 1 - j } else { j } as f32 / ROWS as f32;
            let u = i as f32 / COLS as f32;
            let around = REACH * (2.0 * u - 1.0);
            // Points of uneven width and length look cut by hand.
            let place = 8.0 * u + 0.22 * (TAU * 2.0 * u + 0.6).sin();
            let tooth = 1.0 - (2.0 * place.fract() - 1.0).abs();
            let long = 11.0 + 4.0 * (2.4 * place.floor()).sin();
            let end = hairline(around.abs()) - long * tooth.powf(0.75);
            let polar = (end / 112.0).acos().to_degrees();
            let lift = 1.5 - if inside { 5.0 } else { 0.0 };
            (
                back(180.0 + around, 50.0 + (polar - 50.0) * t, lift),
                Tile::Cap.uv(u, 0.30 + 0.62 * t),
                if inside { 0.62 } else { 0.94 },
            )
        });
    }

    fn gathered(&mut self) {
        // Broad combed sections from the whorl to the ties. They never move.
        for side in [-1.0, 1.0] {
            let tie = Vec3::new(side * TIE.x, TIE.y, TIE.z);
            let hang = Vec3::new(side * 0.4, 0.0, -1.0);
            for (i, (yaw, width, lift)) in [
                (174.0, 30.0, 1.5),
                (146.0, 34.0, 3.5),
                (118.0, 30.0, 4.5),
                (94.0, 27.0, 3.5),
                (74.0, 22.0, 2.0),
            ]
            .into_iter()
            .enumerate()
            {
                let points = [
                    back(side * yaw * 0.8, 7.0, -9.0),
                    back(side * yaw, 34.0, 0.6 * lift),
                    back(side * yaw, 60.0, lift + 1.5),
                    back(side * yaw, 80.0, lift).lerp(tie, 0.45) + hang * 4.0,
                    tie,
                ];
                let mut shape = Clump::new(Tile::LockA, width);
                (shape.root, shape.taper, shape.depth) = (0.25, 0.62, 7.0);
                (shape.flip, shape.shade, shape.span) = (i % 2 == 0, 0.97, 0.40);
                self.clump(Hold::Still, &points, hang, shape);
            }
        }
        // Over the parting one lock falls straight, two cross on top of it.
        // They rise out of the crown, so the braid has no loose ends.
        let straight = [
            back(180.0, 16.0, -5.0),
            back(180.0, 56.0, 1.0),
            back(180.0, 90.0, 3.0),
            Vec3::new(0.0, -66.0, -97.0),
            Vec3::new(0.0, -106.0, -78.0),
        ];
        let left = [
            back(128.0, 24.0, -7.0),
            back(142.0, 58.0, 1.5),
            back(166.0, 88.0, 6.0),
            Vec3::new(-11.0, -52.0, -103.0),
            Vec3::new(-24.0, -96.0, -86.0),
        ];
        let right = [
            back(-126.0, 22.0, -7.0),
            back(-141.0, 55.0, 2.5),
            back(-167.0, 85.0, 9.0),
            Vec3::new(13.0, -48.0, -106.0),
            Vec3::new(28.0, -92.0, -88.0),
        ];
        for (points, width, shade) in [
            (straight, 25.0, 0.90),
            (left, 21.0, 0.97),
            (right, 21.0, 1.0),
        ] {
            let mut shape = Clump::new(Tile::LockA, width);
            (shape.root, shape.taper, shape.depth) = (0.20, 0.54, 5.0);
            (shape.flip, shape.span, shape.shade) = (points[1].x > 0.0, 0.46, shade);
            self.clump(Hold::Still, &points, Vec3::NEG_Z, shape);
        }
    }

    /// The parting sits off centre. One wide lock sweeps across the forehead
    /// and ends between the eyes, two curtains frame the cheeks.
    fn bangs(&mut self) {
        // Width, lift and the path as X and Y on the hair volume.
        type Lock = (f32, f32, [(f32, f32); 5]);
        let locks: [Lock; 10] = [
            // Curtain on the side of the parting.
            (
                24.0,
                7.0,
                [
                    (-50.0, 74.0),
                    (-70.0, 28.0),
                    (-77.0, -18.0),
                    (-79.0, -60.0),
                    (-46.0, -88.0),
                ],
            ),
            (
                15.0,
                11.0,
                [
                    (-44.0, 76.0),
                    (-60.0, 36.0),
                    (-71.0, -4.0),
                    (-76.0, -42.0),
                    (-55.0, -68.0),
                ],
            ),
            // Curtain on the other side.
            (
                25.0,
                7.0,
                [
                    (46.0, 76.0),
                    (69.0, 32.0),
                    (77.0, -16.0),
                    (79.0, -60.0),
                    (45.0, -90.0),
                ],
            ),
            (
                16.0,
                11.0,
                [
                    (38.0, 78.0),
                    (58.0, 42.0),
                    (71.0, 2.0),
                    (76.0, -40.0),
                    (52.0, -72.0),
                ],
            ),
            // Fill between the sweep and the far curtain.
            (
                22.0,
                9.0,
                [
                    (20.0, 82.0),
                    (40.0, 54.0),
                    (57.0, 26.0),
                    (69.0, 0.0),
                    (75.0, -26.0),
                ],
            ),
            (
                19.0,
                12.0,
                [
                    (6.0, 82.0),
                    (20.0, 56.0),
                    (31.0, 30.0),
                    (40.0, 6.0),
                    (54.0, -20.0),
                ],
            ),
            // The sweep bends towards the nose, its points end between the eyes.
            (
                24.0,
                10.0,
                [
                    (-19.0, 80.0),
                    (-18.0, 46.0),
                    (-14.0, 12.0),
                    (-5.0, -23.0),
                    (23.0, -59.0),
                ],
            ),
            (
                13.0,
                12.5,
                [
                    (-11.0, 82.0),
                    (-7.0, 50.0),
                    (-2.0, 18.0),
                    (3.0, -13.0),
                    (17.0, -43.0),
                ],
            ),
            (
                12.0,
                10.0,
                [
                    (0.0, 82.0),
                    (7.0, 52.0),
                    (12.0, 23.0),
                    (15.0, -4.0),
                    (26.0, -29.0),
                ],
            ),
            // One thin strand in the gap.
            (
                4.5,
                14.0,
                [
                    (-33.0, 78.0),
                    (-37.0, 48.0),
                    (-43.0, 20.0),
                    (-50.0, -4.0),
                    (-60.0, -24.0),
                ],
            ),
        ];
        for (width, lift, path) in locks {
            let root = front(0.55 * path[0].0 - 8.0, 106.0, -4.0) - Vec3::Z * 34.0;
            let on = |k: usize| {
                let end = [0.10, 0.75, 1.0, 0.85, 0.45][k];
                front(path[k].0, path[k].1, lift * end)
            };
            let points = [root, on(0), on(1), on(2), on(3), on(4)];
            let mut shape = Clump::new(Tile::Fringe, width);
            (shape.root, shape.taper) = (0.45, 0.46);
            shape.depth = 0.20 * width + 1.4;
            (shape.flip, shape.wrap) = (path[4].0 < 0.0, [96.0; 2]);
            self.clump(Hold::Loose(Zone::Fringe, 0.46), &points, Vec3::Z, shape);
        }
    }

    fn sides(&mut self) {
        for side in [-1.0, 1.0] {
            let at = |x: f32, y: f32, z: f32| Vec3::new(side * x, y, z);
            let part = |x: f32| front(-6.0 + side * x, 104.0, -4.0) - Vec3::Z * 30.0;
            let hang = at(0.62, 0.0, 0.78);
            // From the inside out, the way the locks lie on each other.
            // A flick below the brim opens the outline at the cheek.
            for (width, drop) in [(17.0, 0.0), (10.0, 20.0)] {
                let points = [
                    at(82.0, 50.0, 0.0),
                    at(103.0, 8.0 - drop, 5.0),
                    at(107.0, -34.0 - drop, 8.0),
                    at(116.0, -68.0 - drop, 13.0),
                    at(144.0 - 0.8 * drop, -92.0 - drop, 22.0),
                ];
                let mut shape = Clump::new(Tile::LockB, width);
                (shape.root, shape.taper, shape.span) = (0.7, 0.46, 0.62);
                shape.depth = 4.5;
                self.clump(
                    Hold::Loose(Zone::Temple, 0.44),
                    &points,
                    at(0.8, 0.0, 0.6),
                    shape,
                );
            }
            // Long tresses in front of the ears that rest on the chest.
            for (width, points) in [
                (
                    13.0,
                    [
                        part(26.0),
                        at(76.0, 66.0, 20.0),
                        at(99.0, 4.0, 14.0),
                        at(100.0, -66.0, 22.0),
                        at(96.0, -126.0, 46.0),
                        at(101.0, -180.0, 68.0),
                        at(92.0, -232.0, 80.0),
                    ],
                ),
                (
                    21.0,
                    [
                        part(24.0),
                        at(76.0, 66.0, 28.0),
                        at(97.0, 6.0, 28.0),
                        at(92.0, -66.0, 36.0),
                        at(82.0, -130.0, 58.0),
                        at(84.0, -194.0, 80.0),
                        at(70.0, -262.0, 88.0),
                    ],
                ),
            ] {
                let mut shape = Clump::new(Tile::LockA, width);
                (shape.root, shape.taper, shape.flip) = (0.55, 0.60, side < 0.0);
                (shape.depth, shape.wrap) = (0.24 * width + 1.5, [130.0; 2]);
                self.clump(Hold::Loose(Zone::Temple, 0.36), &points, hang, shape);
            }
            // Closes the temple between the curtain and the tresses.
            let mut shape = Clump::new(Tile::LockB, 19.0);
            (shape.root, shape.taper, shape.shade) = (0.6, 0.40, 0.96);
            (shape.depth, shape.span) = (5.0, 0.60);
            let points = [
                part(25.0),
                at(72.0, 70.0, 44.0),
                at(89.0, 12.0, 50.0),
                at(88.0, -44.0, 50.0),
                at(78.0, -98.0, 58.0),
            ];
            self.clump(
                Hold::Loose(Zone::Temple, 0.46),
                &points,
                at(0.8, 0.0, 0.6),
                shape,
            );
        }
    }

    fn tails(&mut self) {
        // Offset from the main mass, length, half-width and depth.
        let masses = [
            (0.0, 0.0, 1.00, 42.0, 24.0, Tile::LockA),
            (22.0, -4.0, 0.86, 27.0, 15.0, Tile::LockB),
            (-21.0, -7.0, 0.93, 27.0, 16.0, Tile::LockB),
            (3.0, -20.0, 0.78, 32.0, 14.0, Tile::LockA),
            (8.0, 17.0, 0.70, 21.0, 11.0, Tile::LockA),
        ];
        for side in [-1.0, 1.0] {
            // From the inside out.
            for i in [4, 0, 1, 2, 3] {
                let (dx, dz, length, width, depth, tile) = masses[i];
                // Out from the head, down behind the arm, then forward again.
                let line = [
                    (0.0, 0.0, 0.0),
                    (20.0, -34.0, -22.0),
                    (42.0, -150.0, -62.0),
                    (74.0, -300.0, -104.0),
                    (104.0, -450.0, -112.0),
                    (100.0, -590.0, -78.0),
                    (62.0, -700.0, -40.0),
                ];
                let curl = [0.0, 16.0, -14.0, 26.0, 8.0][i];
                let points = line.map(|(x, y, z)| {
                    let open = smoothstep01(-y / 210.0);
                    let end = smoothstep01((-y - 430.0) / 270.0);
                    TIE * Vec3::new(side, 1.0, 1.0)
                        + Vec3::new(
                            side * (x + dx * open + curl * end),
                            y * length,
                            z + dz * open,
                        )
                });
                let mut shape = Clump::new(tile, width);
                shape.root = 0.34;
                shape.taper = if i == 0 { 0.56 } else { 0.46 };
                (shape.depth, shape.wrap) = (depth, [260.0; 2]);
                (shape.flip, shape.shade) = ((side > 0.0) == (i % 2 == 0), 1.0);
                let hang = Vec3::new(side * 0.55, 0.0, -0.80);
                self.clump(Hold::Loose(Zone::Tail, 0.03), &points, hang, shape);
            }
        }
    }
}

pub(super) fn cut(cut: &mut Cut) {
    cut.painted_scalp();
    cut.nape();
    cut.gathered();
    cut.bangs();
    cut.sides();
    cut.tails();
}
