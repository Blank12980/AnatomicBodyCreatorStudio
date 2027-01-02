//! Folded paper, woven edging and embroidered relief on the existing cloth.
use super::{Dye, Finish, Frame, Piece, Vec3, GOLD, INK, PI, PLUM, ROSE, SILK, TAU};
pub(super) fn flower(m: &mut Piece, f: Frame, size: f32) {
    for j in 0..10 {
        let a = TAU * (j as f32 + if j < 5 { 0. } else { 0.5 }) / 5.;
        let d = f.x * a.sin() + f.y * a.cos();
        let x = f.x * a.cos() - f.y * a.sin();
        let inner = j >= 5;
        let r = if inner { size * 0.66 } else { size };
        m.grid(12, 12, false, Finish::Cloth, |u, t| {
            let v = 2. * u - 1.;
            let tip = (PI * t).sin().max(0.).sqrt();
            let y = t * (1. - 0.17 * v * v);
            let p = f.origin
                + d * r * y
                + x * (0.62 * r * v * tip)
                + f.z * r * (0.16 * v * v + 0.17 * y * y + if inner { 0.21 } else { 0. });
            let color = if inner { [0.85, 0.092, 0.075] } else { ROSE };
            (p, color.map(|c| c * (0.55 + 0.6 * t)))
        });
    }
    for j in 0..6 {
        let a = j as f32 * PI / 3.;
        let pt = f.at(size * 0.145 * a.sin(), size * 0.145 * a.cos(), size * 0.32);
        m.bead(
            pt,
            f.axes(size * 0.08, size * 0.08, size * 0.08),
            Finish::Metal,
            GOLD,
        );
    }
}
pub(super) fn crown(m: &mut Piece, f: Frame, k: f32, dye: Dye) {
    let tag = |u: f32, t: f32| {
        let x = 2. * u - 1.;
        f.at(
            32. * k * x * (0.58 + 0.42 * t),
            k * (12. + t * (97. - 20. * x.abs())),
            k * (150. + t * 7. - 4. * x * x),
        )
    };
    m.grid(16, 16, false, Finish::Cloth, |u, t| {
        (tag(u, t), SILK.map(|c| c * (0.73 + 0.21 * t)))
    });
    for u in [0., 1.] {
        m.cord(12, f.z, 1.5, GOLD, |t| tag(u, t));
    }
    for v in [0., 1.] {
        m.cord(18, f.z, 1.5, GOLD, |u| tag(u, v));
    }
    // Split leaf seal. Its strokes follow the paper's folded surface.
    for side in [-1., 1.] {
        m.grid(8, 24, false, Finish::Leather, |u, t| {
            let dx = side * ((PI * t).sin() * (0.105 + 0.19 * u) + 0.04 * t);
            let at = tag(0.5 + dx, 0.33 + 0.47 * t) + f.z * 1.4;
            (at, INK)
        });
    }
    m.cord(14, f.x, 2.8, INK, |t| tag(0.5, 0.16 + t * 0.36) + f.z * 2.);
    m.bead(
        tag(0.5, 0.56) + f.z * 2.,
        f.axes(3.8, 5., 1.9),
        Finish::Stone,
        ROSE,
    );
    for side in [-1., 1.] {
        let ribbon = |u: f32, t: f32| {
            let edge = (2. * u - 1.) * (9. + 8. * t);
            f.at(
                side * (111. + 86. * t + edge) * k,
                k * (-2. - 232. * t + 29. * (PI * t).sin() - 0.29 * edge),
                k * (-65. - 27. * t + 13. * (TAU * t).sin() + side * edge * 0.44),
            )
        };
        m.grid(10, 36, false, Finish::Cloth, |u, t| {
            let col = if t > 0.95 { PLUM } else { dye };
            (
                ribbon(u, t),
                col.map(|v| v * (0.66 + 0.54 * (u * PI).sin())),
            )
        });
        for u in [0., 1.] {
            m.cord(36, f.z, 1.1, PLUM, |t| ribbon(u, t));
        }
        m.cord(8, f.z, 1.6, GOLD, |t| ribbon(t, 0.968));
        let end = ribbon(0.5, 1.);
        m.bead(end, f.axes(4., 7., 4.), Finish::Metal, GOLD);
    }
    for (x, y, size) in [(103., 36., 32.), (134., 58., 21.), (125., 20., 18.)] {
        let origin = f.at(k * x, k * y, k * (94. - 0.64 * (x - 103.)));
        m.cord(10, f.z, 2.3, PLUM, |t| {
            f.at(101. * k, 14. * k, 68. * k).lerp(origin, t)
        });
        flower(m, Frame::new(origin, f.y, f.z + 0.48 * f.x), size * k);
    }
}
pub(super) fn scrolls(m: &mut Piece, normal: Vec3, surface: impl Fn(f32, f32) -> Vec3) {
    // Nested scrollwork in surface coordinates rather than a tangent decal.
    for side in [-1., 1.] {
        for j in 0..3 {
            let center = side * (0.57 + 0.29 * j as f32);
            let y = 1092. + j as f32 * 44.;
            m.cord(42, normal, 1.6, SILK, |t| {
                let a = 2.28 * PI * t;
                let r = 1. - 0.91 * t;
                surface(center + side * r * 0.32 * a.sin(), y + r * 43. * a.cos())
            });
        }
    }
}
