//! What the sliders of brow, cheeks, jaw, chin and eyes do to a drawn head.
//! Wide soft fields on the finished face, so its outline stays one clean
//! curve. Millimetres of the head, the eye line is zero.
use super::super::{CharacterGender, FaceAnatomyParams};
use super::nose::Nose;
use super::visage::{bell, ramp, Mask, AXIS};
use super::{Vec2, Vec3};

/// Heights that the fields are centred on, and how far they reach up and
/// down: a long face needs longer fields.
struct Form {
    eye: Vec2,
    brow: f32,
    bone: f32,
    cheek: f32,
    jaw: f32,
    chin: f32,
    reach: f32,
}

impl Form {
    fn of(mask: Mask) -> Self {
        let [brow, bone, cheek, jaw, chin, reach] = match mask {
            Mask::Doll => [24.0, -26.0, -44.0, -54.0, -78.0, 0.95],
            Mask::Adult(CharacterGender::Female) => [20.0, -22.0, -46.0, -63.0, -84.0, 1.0],
            Mask::Adult(CharacterGender::Male) => [17.0, -20.0, -46.0, -66.0, -90.0, 1.4],
        };
        Self {
            eye: mask.eye(),
            brow,
            bone,
            cheek,
            jaw,
            chin,
            reach,
        }
    }

    /// Way of an eye with everything around it. The bridge of the nose keeps
    /// its place, or both halves of the face would meet there.
    fn with_eye(&self, at: Vec2, f: &FaceAnatomyParams) -> Vec3 {
        let x = at.x.abs();
        let share = bell((x - self.eye.x) / 27.0, (at.y - self.eye.y) / 21.0) * ramp(3.0, 16.0, x);
        let way = Vec3::new(5.0 * f.eye_spacing, 5.5 * f.eye_height, 5.5 * f.eye_depth);
        way * Vec3::new(1.0f32.copysign(at.x), 1.0, 1.0) * share
    }

    /// Way of a place on the head for these sliders.
    fn reshape(&self, at: Vec3, f: &FaceAnatomyParams) -> Vec3 {
        let (x, y) = (at.x.abs(), at.y);
        let ray = Vec2::new(x, at.z - AXIS);
        // Zero in front, 90 degrees at the side of the head.
        let turn = ray.x.atan2(ray.y).to_degrees();
        let near = |angle: f32, wide: f32, height: f32, tall: f32| {
            bell((turn - angle) / wide, (y - height) / (tall * self.reach))
        };
        let bone = near(46.0, 27.0, self.bone + 5.0 * f.cheekbone_height, 15.0);
        let jaw = near(84.0, 36.0, self.jaw, 23.0);
        let out = 3.4 * f.cheekbone_prominence * bone
            + 3.8 * f.cheek_fullness * near(50.0, 32.0, self.cheek, 18.0)
            + 5.2 * f.jaw_angle * jaw;
        let out = ray.normalize_or(Vec2::Y) * out;

        let chin = bell(0.0, (y - self.chin) / (16.0 * self.reach));
        let wide = 0.17 * f.chin_width * x * chin * ramp(80.0, 42.0, turn);
        let front = ramp(24.0, 50.0, at.z);
        let fore = front
            * (4.4 * f.chin_projection * chin * bell(x / 24.0, 0.0)
                + 4.6 * f.brow_ridge * bell((x - 22.0) / 34.0, (y - self.brow) / 12.0));
        let up = 3.0 * f.cheekbone_height * bone - 1.6 * f.jaw_angle * jaw;
        let form = Vec3::new((out.x + wide) * 1.0f32.copysign(at.x), up, out.y + fore);
        form + self.with_eye(at.truncate(), f) * front
    }
}

/// What all the sliders together do to a drawn head.
pub(super) struct Reshape {
    form: Form,
    nose: &'static Nose,
    asked: FaceAnatomyParams,
}

impl Reshape {
    pub(super) fn new(mask: Mask, asked: FaceAnatomyParams) -> Self {
        Self {
            form: Form::of(mask),
            nose: Nose::of(mask),
            asked,
        }
    }

    /// Way of a place on the head as it was drawn.
    pub(super) fn way(&self, at: Vec3) -> Vec3 {
        // Above the forehead and below the throat nothing changes.
        if !(-150.0..70.0).contains(&at.y) {
            return Vec3::ZERO;
        }
        let way = self.form.reshape(at, &self.asked);
        if at.z > 50.0 {
            way + self.nose.reshape(at.truncate(), &self.asked)
        } else {
            way
        }
    }

    /// Depth of the face in front view, from the one that was drawn.
    pub(super) fn depth(&self, at: Vec2, drawn: impl Fn(Vec2) -> f32) -> f32 {
        let moved = |from: Vec2| self.way(from.extend(drawn(from)));
        // The place that has come to lie here.
        let from = (0..5).fold(at, |from, _| at - moved(from).truncate());
        drawn(from) + moved(from).z
    }
}

#[cfg(test)]
mod tests {
    use super::super::visage::{Slider, FORM};
    use super::*;
    use CharacterGender::{Female, Male};

    const MASKS: [Mask; 3] = [Mask::Doll, Mask::Adult(Female), Mask::Adult(Male)];

    /// Eye spacing to chin projection. The nose has fields of its own.
    fn sliders() -> &'static [Slider] {
        &FORM[..10]
    }

    /// A place on a plain round head.
    fn head(turn: f32, y: f32) -> Vec3 {
        let (s, c) = turn.to_radians().sin_cos();
        Vec3::new(72.0 * s, y, AXIS + 78.0 * c)
    }

    fn places() -> impl Iterator<Item = (f32, f32)> {
        let row = |y: i32| (-26..=26).map(move |t| (5.0 * t as f32, 4.0 * y as f32));
        (-32..=14).flat_map(row)
    }

    #[test]
    fn every_slider_forms_its_part_alike_on_both_sides() {
        for mask in MASKS {
            let form = Form::of(mask);
            for (k, slider) in sliders().iter().enumerate() {
                for far in [-1.0, 1.0] {
                    let mut f = FaceAnatomyParams::default();
                    *slider(&mut f) = far;
                    let way = |(turn, y)| form.reshape(head(turn, y), &f);
                    let most = places().map(|p| way(p).length()).fold(0.0, f32::max);
                    assert!((1.5..9.0).contains(&most), "{mask:?} {k} {most}");
                    for (turn, y) in places() {
                        let (one, other) = (way((turn, y)), way((-turn, y)));
                        let even = other * Vec3::new(-1.0, 1.0, 1.0);
                        assert!(one.distance(even) < 1e-3, "{mask:?} {k} {turn} {y}");
                    }
                    // Forehead, throat and the back of the head stay.
                    for p in [(0.0, 62.0), (0.0, -150.0), (180.0, -40.0)] {
                        assert!(way(p).length() < 0.4, "{mask:?} {k} {p:?} {}", way(p));
                    }
                    // The first three belong to the eyes, the others do not.
                    let eye = form.reshape(mask.eye().extend(mask.surface(mask.eye())), &f);
                    assert_eq!(eye.length() > 4.0, k < 3, "{mask:?} {k} {eye}");
                }
            }
        }
    }

    #[test]
    fn no_mix_of_sliders_folds_the_head() {
        for mask in MASKS {
            let form = Form::of(mask);
            for mix in 0..1u32 << sliders().len() {
                let mut f = FaceAnatomyParams::default();
                for (i, slider) in sliders().iter().enumerate() {
                    *slider(&mut f) = if mix >> i & 1 == 1 { 1.0 } else { -1.0 };
                }
                let at = |turn, y| head(turn, y) + form.reshape(head(turn, y), &f);
                for (turn, y) in places() {
                    let p = at(turn, y);
                    let (side, up) = (at(turn + 1.0, y) - p, at(turn, y + 1.0) - p);
                    let out = (head(turn, y) - Vec3::new(0.0, y, AXIS)).normalize();
                    let area = side.cross(up).dot(out);
                    // A degree around the head is about 1.3 mm wide.
                    assert!(area > 0.35, "{mask:?} {mix:b} {area} at {turn} {y}");
                }
            }
        }
    }

    #[test]
    fn depth_around_the_eye_belongs_to_what_has_moved_there() {
        for mask in MASKS {
            let drawn = |p: Vec2| mask.surface(p);
            for mix in 0..1u32 << 6 {
                let mut f = FaceAnatomyParams::default();
                for (i, slider) in sliders()[..6].iter().enumerate() {
                    *slider(&mut f) = if mix >> i & 1 == 1 { 1.0 } else { -1.0 };
                }
                let shape = Reshape::new(mask, f);
                for (x, y) in (-4..=4).flat_map(|i| (-4..=6).map(move |j| (i, j))) {
                    let from = mask.eye() + Vec2::new(5.0 * x as f32, 5.0 * y as f32);
                    let to = from.extend(drawn(from)) + shape.way(from.extend(drawn(from)));
                    let miss = shape.depth(to.truncate(), drawn) - to.z;
                    assert!(miss.abs() < 0.15, "{mask:?} {mix:b} {from}: {miss}");
                }
            }
        }
    }
}
