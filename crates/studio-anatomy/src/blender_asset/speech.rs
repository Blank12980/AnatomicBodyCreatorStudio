//! Every feature of the face by itself. The offsets are added to the chosen
//! expression, so that exported models can blink with one eye and speak.
use super::ExpressionBlendParams;

/// Zero leaves the expression as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FacePose {
    /// Closing of the left and of the right eye, 0 to 1.
    pub lids: [f32; 2],
    /// Lids that open wide or narrow the eye from both sides, 0 to 1.
    pub wide: f32,
    pub squint: f32,
    /// Way of the inner and of the outer end of the brows, millimetres up.
    pub brows: [f32; 2],
    /// Brows that move together over the nose, millimetres.
    pub frown: f32,
    /// Corners of the mouth, millimetres outwards and up.
    pub corners: [f32; 2],
    /// Upper lip that makes the mouth round, 0 to 1.
    pub round: f32,
    /// Lips pushed forward, millimetres.
    pub pout: f32,
    pub jaw: f32,
}

impl FacePose {
    /// A calm face with a hint of a smile and heavy lids.
    pub const RELAXED: Self = Self {
        lids: [0.30; 2],
        brows: [1.2, -0.6],
        corners: [1.6, 3.4],
        ..Self::REST
    };
    /// Shapes of the mouth for speech, named like in VRM.
    pub const VOWELS: [(&'static str, Self); 5] = [
        (
            "aa",
            Self {
                jaw: 0.55,
                ..Self::REST
            },
        ),
        (
            "ih",
            Self {
                corners: [3.4, 0.6],
                jaw: 0.20,
                ..Self::REST
            },
        ),
        (
            "ou",
            Self {
                corners: [-8.6, -0.6],
                round: 0.42,
                pout: 3.0,
                jaw: 0.26,
                ..Self::REST
            },
        ),
        (
            "ee",
            Self {
                corners: [4.6, 1.6],
                round: 0.25,
                jaw: 0.24,
                ..Self::REST
            },
        ),
        (
            "oh",
            Self {
                corners: [-5.4, 0.0],
                round: 0.75,
                pout: 1.2,
                jaw: 0.42,
                ..Self::REST
            },
        ),
    ];
    const REST: Self = Self {
        lids: [0.0; 2],
        wide: 0.0,
        squint: 0.0,
        brows: [0.0; 2],
        frown: 0.0,
        corners: [0.0; 2],
        round: 0.0,
        pout: 0.0,
        jaw: 0.0,
    };

    pub(super) fn add_to(&self, e: &mut ExpressionBlendParams) {
        const MM: f32 = 0.001;
        e.blink_l = e.blink_l.max(self.lids[0]);
        e.blink_r = e.blink_r.max(self.lids[1]);
        e.eye_wide += self.wide;
        e.eye_squint += self.squint;
        e.brow_inner_y += self.brows[0] * MM;
        e.brow_outer_y += self.brows[1] * MM;
        e.brow_furrow_x += self.frown * MM;
        e.smile_width += self.corners[0] * MM;
        e.smile_corners_y += self.corners[1] * MM;
        e.mouth_open_o += self.round;
        e.mouth_pout += self.pout * MM;
        e.jaw_open += self.jaw;
    }

    /// Every value, for change detection.
    pub(super) fn values(&self) -> [f32; 12] {
        [
            self.lids[0],
            self.lids[1],
            self.wide,
            self.squint,
            self.brows[0],
            self.brows[1],
            self.frown,
            self.corners[0],
            self.corners[1],
            self.round,
            self.pout,
            self.jaw,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::super::couture::tests::asset;
    use super::super::{deform_sculpted_character, CausalDeformParams, MeshDetailLevel, Vec3};
    use super::*;

    /// Width and height of the gap between the lips, and how far the left and
    /// the right eye are open, millimetres.
    fn face(p: &CausalDeformParams) -> [f32; 4] {
        let ch = deform_sculpted_character(asset("female"), p, MeshDetailLevel::Draft);
        let points = |name: &str| -> Vec<Vec3> {
            let start = format!("Drawn | {name}");
            let part = ch.submeshes.iter().find(|s| s.name.starts_with(&start));
            part.unwrap()
                .vertices
                .iter()
                .map(|v| v.pos * 1000.0)
                .collect()
        };
        let range = |all: &mut dyn Iterator<Item = f32>| {
            let ends = all.fold([f32::MAX, f32::MIN], |[a, b], v| [a.min(v), b.max(v)]);
            ends[1] - ends[0]
        };
        // The mesh starts with the edge of the lips.
        let mouth = points("Mouth");
        let lips = &mouth[..38];
        let eyes = points("Eyes");
        let eye = |sign: f32| {
            let own = || eyes.iter().filter(move |p| p.x * sign > 0.0);
            let middle = own().map(|p| p.x).sum::<f32>() / own().count() as f32;
            let near = own().filter(|p| (p.x - middle).abs() < 1.5);
            range(&mut near.map(|p| p.y))
        };
        [
            range(&mut lips.iter().map(|p| p.x)),
            range(&mut lips.iter().filter(|p| p.x.abs() < 3.0).map(|p| p.y)),
            eye(1.0),
            eye(-1.0),
        ]
    }

    #[test]
    fn vowels_shape_the_mouth_and_leave_the_eyes_alone() {
        let mut p = CausalDeformParams::default();
        p.design.adult = true;
        let calm = face(&p);
        let [aa, ih, ou, ee, oh] = FacePose::VOWELS.map(|(_, pose)| {
            p.face_pose = pose;
            let now = face(&p);
            assert!((now[2] - calm[2]).abs() < 0.05 && (now[3] - calm[3]).abs() < 0.05);
            assert!(now[1] > calm[1] + 1.5, "{now:?} against {calm:?}");
            [now[0], now[1]]
        });
        assert!(ou[0] < calm[0] - 6.0 && ou[0] < oh[0], "{ou:?} {oh:?}");
        assert!(ee[0] > ih[0] && ih[0] > aa[0] + 2.0, "{ee:?} {ih:?} {aa:?}");
        assert!(aa[1] > ih[1] + 1.0 && oh[1] > ou[1] + 1.0);
    }

    #[test]
    fn a_wink_closes_one_eye_on_top_of_the_mood() {
        let mut p = CausalDeformParams::default();
        p.design.adult = true;
        let open = face(&p);
        p.face_pose.lids = [1.0, 0.0];
        let wink = face(&p);
        assert!(
            open[2] > 8.0 && wink[2] < 0.35 * open[2],
            "{wink:?} {open:?}"
        );
        assert!((wink[3] - open[3]).abs() < 0.05, "{wink:?} {open:?}");
        assert_eq!(p.at_ease().face_pose, FacePose::default());
    }
}
