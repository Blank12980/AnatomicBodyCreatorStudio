//! The nose of a drawn face and what its sliders do. Millimetres of the head,
//! the eye line is zero.
use super::super::{CharacterGender, FaceAnatomyParams};
use super::visage::{bell, curve, ramp, Mask};
use super::{Vec2, Vec3};

/// The ridge is a height over the face. Wings and nostrils belong to the
/// relief of each face.
pub(super) struct Nose {
    /// Rise along the middle, from the root down.
    rise: &'static [(f32, f32)],
    /// Half width of the ridge.
    width: &'static [(f32, f32)],
    /// Where the ridge begins, its highest point and where it meets the lip.
    root: f32,
    tip: f32,
    base: f32,
    /// Middle of a wing.
    wing: Vec2,
    /// Size of the nose against that of the woman.
    size: f32,
}

const DOLL: Nose = Nose {
    rise: &[
        (9.0, 0.0),
        (-2.0, 0.6),
        (-9.0, 2.4),
        (-16.0, 5.0),
        (-23.0, 8.8),
        (-29.0, 11.8),
        (-33.0, 12.8),
        (-36.5, 10.8),
        (-39.5, 5.6),
        (-42.5, 1.8),
        (-47.0, 0.2),
        (-51.0, 0.0),
    ],
    width: &[
        (9.0, 9.0),
        (-9.0, 6.4),
        (-23.0, 6.4),
        (-33.0, 7.0),
        (-40.0, 8.6),
        (-51.0, 9.0),
    ],
    root: -5.0,
    tip: -33.0,
    base: -42.0,
    wing: Vec2::new(7.6, -36.2),
    size: 0.85,
};

const WOMAN: Nose = Nose {
    rise: &[
        (12.0, 0.0),
        (3.0, 0.4),
        (-5.0, 1.6),
        (-13.0, 3.6),
        (-21.0, 6.6),
        (-28.0, 10.4),
        (-33.0, 13.8),
        (-36.0, 14.8),
        (-38.8, 12.8),
        (-41.4, 8.0),
        (-44.0, 3.8),
        (-47.4, 1.0),
        (-52.0, 0.0),
    ],
    width: &[
        (12.0, 9.0),
        (-5.0, 5.4),
        (-21.0, 5.0),
        (-34.0, 5.8),
        (-42.0, 6.6),
        (-50.0, 8.0),
    ],
    root: -4.0,
    tip: -36.0,
    base: -44.0,
    wing: Vec2::new(8.0, -36.6),
    size: 1.0,
};

const MAN: Nose = Nose {
    rise: &[
        (16.0, 0.0),
        (6.0, 1.6),
        (-3.0, 5.0),
        (-12.0, 9.4),
        (-21.0, 13.4),
        (-29.0, 17.0),
        (-34.0, 18.8),
        (-37.5, 18.6),
        (-41.0, 15.0),
        (-44.0, 8.0),
        (-47.0, 3.0),
        (-51.0, 0.6),
        (-55.0, 0.0),
    ],
    width: &[
        (16.0, 12.0),
        (-3.0, 8.0),
        (-21.0, 7.8),
        (-37.0, 8.8),
        (-52.0, 10.0),
    ],
    root: -2.0,
    tip: -36.5,
    base: -46.5,
    wing: Vec2::new(10.6, -40.0),
    size: 1.25,
};

impl Nose {
    pub(super) fn of(mask: Mask) -> &'static Self {
        match mask {
            Mask::Doll => &DOLL,
            Mask::Adult(CharacterGender::Female) => &WOMAN,
            Mask::Adult(CharacterGender::Male) => &MAN,
        }
    }

    /// Height of the ridge over the face and its half width.
    pub(super) fn ridge(&self, y: f32) -> (f32, f32) {
        (curve(self.rise, y), curve(self.width, y))
    }

    /// Way of a place of the face for these sliders. It slides over the face
    /// or rises from it. Places never pass each other, so nothing folds.
    pub(super) fn reshape(&self, at: Vec2, f: &FaceAnatomyParams) -> Vec3 {
        let (x, y) = (at.x.abs(), at.y);
        let size = self.size;
        let (wing, tip) = (self.wing, self.tip);
        // The whole nose moves as one between its root and the upper lip.
        let along = ramp(self.root, tip, y) * ramp(self.base - 9.0, self.base + 1.0, y);
        if x > 30.0 || y > self.root + 16.0 || y < self.base - 12.0 {
            return Vec3::ZERO;
        }
        let near = |cx: f32, cy: f32, w: f32, h: f32| bell((x - cx) / w, (y - cy) / h);

        let down = 3.4 * f.nose_length * along * ramp(26.0, 14.0, x);
        let up = 2.2 * f.nose_tip_upturn * near(0.0, tip, 8.5, 7.0)
            + 1.6 * f.nostril_height * near(wing.x, wing.y, 5.0, 6.0);
        let spread = ramp(1.5, wing.x, x) * ramp(2.6 * wing.x, 1.1 * wing.x, x);
        let out =
            (1.7 * f.nose_width + 0.7 * f.nostril_flare) * spread * bell(0.0, (y - wing.y) / 8.0);
        let aside = 1.5 * f.nose_asymmetry * along * ramp(22.0, 10.0, x);

        let (rise, width) = self.ridge(y);
        let ridge = |wide: f32| rise * bell(x / (width * wide), 0.0);
        let plain = ridge(1.0);
        let bridge = self.root + 0.45 * (tip - self.root);
        let lump = near(wing.x, wing.y, 3.8, 4.6);
        let forward = 0.34 * f.nose_projection * (plain + 2.2 * size * lump)
            + f.nose_bridge_height * (0.8 + 0.2 * rise) * near(0.0, bridge, 1.1 * width, 10.0)
            + (ridge(1.0 + 0.40 * f.nose_bridge_width) - plain) * bell(0.0, (y - bridge) / 11.0)
            + 1.7 * size * f.nose_bridge_curve * near(0.0, bridge - 1.0, width, 6.5)
            + (ridge(1.0 + 0.32 * f.nose_tip_size) - plain) * bell(0.0, (y - tip) / 7.0)
            + size * (0.8 * f.nose_tip_size + 0.5 * f.nose_tip_upturn) * near(0.0, tip, 5.5, 5.5)
            + 1.0 * size * f.nostril_flare * lump;
        Vec3::new(
            out * size * at.x.signum() + aside * size,
            (up - down) * size,
            forward,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::visage::{Slider, FORM};
    use super::*;
    use CharacterGender::{Female, Male};

    const MASKS: [Mask; 3] = [Mask::Doll, Mask::Adult(Female), Mask::Adult(Male)];

    fn sliders() -> &'static [Slider] {
        &FORM[10..]
    }

    fn places() -> impl Iterator<Item = Vec2> {
        let row = |j: i32| (-30..=30).map(move |i| Vec2::new(i as f32, 12.0 - j as f32));
        (0..72).flat_map(row)
    }

    #[test]
    fn every_slider_forms_the_nose_and_leaves_the_rest_of_the_face() {
        for mask in MASKS {
            let nose = Nose::of(mask);
            for slider in sliders() {
                for far in [-1.0, 1.0] {
                    let mut f = FaceAnatomyParams::default();
                    *slider(&mut f) = far;
                    let most = places().map(|q| nose.reshape(q, &f).length());
                    let most = most.fold(0.0, f32::max);
                    assert!((1.0..9.0).contains(&most), "{mask:?} {most}");
                    // Eyes, lips and cheeks keep their place.
                    for (x, y) in [(20.0, 4.0), (30.0, -30.0), (0.0, nose.base - 12.5)] {
                        let way = nose.reshape(Vec2::new(x, y), &f).length();
                        assert!(way < 0.25, "{mask:?} {way} at {x} {y}");
                    }
                }
            }
        }
    }

    #[test]
    fn no_mix_of_sliders_folds_the_nose() {
        for mask in MASKS {
            let nose = Nose::of(mask);
            for mix in 0..1u32 << sliders().len() {
                let mut f = FaceAnatomyParams::default();
                for (i, slider) in sliders().iter().enumerate() {
                    *slider(&mut f) = if mix >> i & 1 == 0 { -1.0 } else { 1.0 };
                }
                for q in places().step_by(7) {
                    let to = |q: Vec2| q + nose.reshape(q, &f).truncate();
                    let (right, above) =
                        (to(q + 0.2 * Vec2::X) - to(q), to(q + 0.2 * Vec2::Y) - to(q));
                    let area = right.perp_dot(above) / 0.04;
                    assert!(area > 0.02, "{mask:?} {mix:b}: {area} at {q}");
                }
            }
        }
    }
}
