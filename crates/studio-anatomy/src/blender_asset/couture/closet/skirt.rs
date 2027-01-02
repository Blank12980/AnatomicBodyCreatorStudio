//! Skirts. The cloth stands on a hull around the hips and both legs, so every
//! step pushes it, and falls straight from wherever it touches.
use super::super::super::astra::Frame;
use super::super::sewing::{Cloth, Stitch};
use super::drape::Body;
use super::hull::Hull;
use super::paint::{Hue, Patch};
use super::pattern::{mix, step};
use super::sewn::Parts;
use super::{Bottom, Closet, Part, Vec3};
use std::f32::consts::{PI, TAU};

/// Upper edge of a skirt on the pattern sheet.
pub(super) const WAIST: f32 = 1034.0;
pub(super) const PLEATS: usize = 22;

/// The body of a skirt in a pose, before its folds.
pub(super) struct Bell {
    pub hull: Hull,
    /// The legs alone. A hand can press the cloth as far as this.
    legs: Hull,
    pleated: bool,
    /// Heights of the waist and of the hem along the axis.
    pub top: f32,
    hem: f32,
}

/// Lower edge of a skirt on the pattern sheet, and how much it widens.
fn cut(closet: &Closet) -> Option<[f32; 2]> {
    let (hem, short, long, flare) = match closet.bottom {
        Bottom::PleatedSkirt => (722.0, 800.0, 520.0, 0.30),
        Bottom::LongSkirt => (330.0, 560.0, 130.0, 0.15),
        _ => return None,
    };
    let by = closet.drop.clamp(-1.0, 1.0);
    let ease = closet.ease.clamp(-1.0, 1.0);
    let wide = if ease < 0.0 { 0.35 } else { 2.0 };
    Some([
        mix(hem, if by < 0.0 { short } else { long }, by.abs()),
        flare * mix(1.0, wide, ease.abs()),
    ])
}

pub(super) fn hem(closet: &Closet) -> Option<f32> {
    cut(closet).map(|[hem, _]| hem)
}

impl Bell {
    /// `legs` are the edges of everything the cloth can lie on.
    pub fn fit(
        closet: &Closet,
        hip: Frame,
        along: impl Fn(f32) -> f32,
        legs: impl Iterator<Item = [Vec3; 2]>,
    ) -> Option<Self> {
        let [hem, flare] = cut(closet)?;
        // Cloth hangs down, the waist sits on the pelvis.
        let up = (hip.y + Vec3::Y).normalize_or(Vec3::Y);
        let frame = Frame::new(hip.origin, up, hip.z);
        let (top, low) = (along(WAIST), along(hem));
        let legs = Hull::wrap(frame, [low - 20.0, top + 30.0], 12.0, legs);
        let hull = legs.fall(along(930.0), flare).taut(0.85, [low, top]);
        Some(Self {
            hull,
            legs,
            pleated: closet.bottom == Bottom::PleatedSkirt,
            top,
            hem: low,
        })
    }

    /// Distance of the cloth from the axis without its folds.
    pub fn radius(&self, a: f32, y: f32) -> f32 {
        let ease = 7.0 + 3.0 * step(y, self.top - 30.0, self.top - 110.0);
        self.hull.eased(a, y, ease)
    }

    /// Lines on the cloth from the hips to the hem.
    pub fn chains(&self, scale: f32) -> impl Iterator<Item = [Vec3; 5]> + '_ {
        const COUNT: usize = 8;
        (0..COUNT).map(move |k| {
            let a = TAU * k as f32 / COUNT as f32;
            [0.0, 0.25, 0.5, 0.75, 1.0].map(|v| {
                let y = mix(self.top - 70.0, self.hem, v);
                self.hull
                    .at(a, y, self.radius(a, y) - self.hull.radius(a, y))
                    * scale
            })
        })
    }

    fn ripple(&self, a: f32, down: f32) -> f32 {
        if self.pleated {
            return 0.0;
        }
        // Soft folds of uneven width, deeper towards the hem.
        let wave = (9.0 * a + 0.6 * (2.0 * a).sin()).cos() + 0.35 * (5.0 * a + 1.0).cos();
        13.0 * down.powf(1.3) * wave
    }
}

/// Way across a knife pleat: out over its face, then back under the next one.
const FOLD: [(f32, f32); 5] = [
    (0.0, 1.0),
    (0.30, 0.72),
    (0.62, 0.36),
    (0.90, 0.02),
    (0.985, 0.0),
];

impl Body<'_> {
    pub(super) fn skirt(&self) -> Parts {
        let Some(bell) = &self.bell else {
            return Parts::new();
        };
        let mut m = Cloth::with_edges(Hue::BottomDark);
        let f = bell.hull.frame;
        let dents = self.dents(f);
        let (cols, rows) = if bell.pleated {
            (PLEATS * FOLD.len(), 14)
        } else {
            (112, 26)
        };
        // Angle and height of the fold at a column.
        let fold = |u: f32| {
            if !bell.pleated {
                return (TAU * u - PI, 0.0);
            }
            let k = (u * cols as f32).round() as usize;
            let (way, high) = FOLD[k % FOLD.len()];
            let a = (k / FOLD.len()) as f32 + way;
            (TAU * a / PLEATS as f32 - PI, high)
        };
        let height = |v: f32| mix(bell.top - 24.0, bell.hem, v);
        // The outline serves both sides of the cloth.
        let outline: Vec<_> = (0..=rows)
            .flat_map(|j| (0..=cols).map(move |i| [i as f32 / cols as f32, j as f32 / rows as f32]))
            .map(|[u, v]| {
                let ((a, high), y) = (fold(u), height(v));
                let deep = 1.2 + 11.0 * v.powf(0.8);
                let folds = high * deep + bell.ripple(a, v);
                let r = bell.radius(a, y);
                let least = bell.legs.radius(a, y).min(r - 9.0) + 5.0;
                (r + folds.max(-6.0)).min(dents.at(a, y)).max(least)
            })
            .collect();
        m.shell(
            [cols, rows],
            1.8,
            [false, false, false, true],
            |_, _| Hue::BottomDark.uv(),
            |u, v, lift| {
                let (a, high) = fold(u);
                let [i, j] = [u * cols as f32, v * rows as f32].map(|x| x.round() as usize);
                let r = outline[j * (cols + 1) + i];
                Stitch {
                    pos: f.origin + f.y * height(v) + f.radial(a) * (r + lift),
                    uv: Patch::Skirt.uv((a + PI) / TAU, v),
                    open: if bell.pleated {
                        0.86 + 0.14 * high
                    } else {
                        1.0
                    },
                }
            },
        );
        bell.band(&mut m);
        Parts::from([(Part::Skirt, m)])
    }
}

impl Bell {
    fn band(&self, m: &mut Cloth) {
        let f = self.hull.frame;
        let round = |a: f32, y: f32, extra: f32| {
            f.origin + f.y * y + f.radial(a) * (self.hull.radius(a, y) + extra)
        };
        m.shell(
            [84, 4],
            2.4,
            [false, false, true, true],
            |_, _| Hue::BottomDark.uv(),
            |u, v, lift| {
                let a = TAU * u - PI;
                let y = self.top + 2.0 - 34.0 * v;
                Stitch::new(
                    round(a, y, 8.6 + 0.8 * (PI * v).sin() + lift),
                    Patch::Waist.uv(u, v),
                )
            },
        );
        // Two buttons at the side of a pleated skirt.
        if self.pleated {
            for y in [-8.0, -24.0] {
                let a = 0.62;
                let at = round(a, self.top + 1.0 + y, 11.4);
                let side = Frame::new(at, f.y, f.radial(a));
                m.bead(at, side.axes(5.2, 5.2, 2.2), Hue::Gold);
            }
        }
    }
}
