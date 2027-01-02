//! Art-directed head proportions. All facial surfaces use the same continuous
//! map in the moving head frame, after skinning and before surface refinement.
use super::couture::visage::FORM;
use super::{
    smoothstep01, CausalDeformParams, ExpressionBlendParams, FaceAnatomyParams, Mat4, Vec3,
};
use crate::face_sculpt::FaceLandmarks;

use serde::{Deserialize, Serialize};

/// In-memory L3 controls. Zero leaves the authored head untouched.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PortraitStyle {
    pub compact: f32,
    pub taper: f32,
    pub profile: f32,
    pub oval: f32,
    pub round_eyes: f32,
    pub relief: f32,
    pub petals: f32,
    pub motion: f32,
}

impl CausalDeformParams {
    /// What gives the head another form than that of the plain mannequin. The
    /// skull under it follows.
    pub(super) fn head_form(&self) -> impl Iterator<Item = f32> {
        let p = &self.portrait;
        let mut face = self.face.clone();
        let sliders = FORM.map(|slider| *slider(&mut face));
        [
            p.compact,
            p.taper,
            p.profile,
            p.oval,
            p.round_eyes,
            p.relief,
            f32::from(u8::from(self.design.drawn)),
            f32::from(u8::from(self.design.adult)),
            face.forehead_height,
        ]
        .into_iter()
        .chain(sliders)
    }
}

/// Transient offsets, separate from the artist's gaze and expression.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FaceMotion {
    pub gaze_yaw_deg: f32,
    pub gaze_pitch_deg: f32,
    pub blink: f32,
    pub cheek_m: Vec3,
}

pub(super) struct HeadMap {
    head: Mat4,
    inverse: Mat4,
    style: PortraitStyle,
    eye_y: f32,
    eye_x: f32,
    origin: Vec3,
    pitch: f32,
    blink: [f32; 2],
    lag: Vec3,
}

fn bell(x: f32) -> f32 {
    (-x * x).exp()
}

impl HeadMap {
    pub(super) fn new(
        head: Mat4,
        lm: &FaceLandmarks,
        p: &CausalDeformParams,
        modelled: &FaceAnatomyParams,
        e: &ExpressionBlendParams,
    ) -> Self {
        let socket = crate::face_sculpt::eye_shift(1., modelled);
        Self {
            head,
            inverse: head.inverse(),
            style: p.portrait,
            origin: Vec3::new(0., lm.eye_l.y, 0.),
            eye_x: (lm.eye_l.x + socket.x) * 1000.,
            eye_y: socket.y * 1000.,
            pitch: e.eye_pitch_deg,
            blink: [e.blink_l, e.blink_r],
            lag: p.face_motion.cheek_m * (1000. * p.portrait.motion),
        }
    }

    pub(super) fn eye_offset(&self) -> f32 {
        self.head
            .transform_vector3(Vec3::Y * (-0.006 * self.style.compact))
            .y
    }

    pub(super) fn map(&self, world: Vec3, lid: bool) -> Vec3 {
        self.reshape(world, lid, self.lag)
    }

    /// How much of it a part of the body takes, by its height in the bind
    /// pose. This keeps the volume of a portrait from catching the shoulders
    /// and raised hands on enlarged heads.
    pub(super) fn share(&self, height: f32) -> f32 {
        smoothstep01((height - self.origin.y + 0.130) / 0.018)
    }

    /// Way of a place under the skin, which neither follows the lids nor the
    /// motion of the cheeks.
    pub(super) fn under(&self, world: Vec3, height: f32) -> Vec3 {
        match self.share(height) {
            share if share > 0.0 => (self.reshape(world, false, Vec3::ZERO) - world) * share,
            _ => Vec3::ZERO,
        }
    }

    fn reshape(&self, world: Vec3, lid: bool, lag: Vec3) -> Vec3 {
        let p = (self.inverse.transform_point3(world) - self.origin) * 1000.;
        let mut delta = if p.y < -162. || p.y > 93. || p.z < -54. {
            Vec3::ZERO
        } else {
            self.features(p, lid, lag)
        };
        let profile = self.style.profile.clamp(0., 1.);
        if profile > 0. {
            let offset = Vec3::Y * (self.eye_y - 6. * self.style.compact);
            delta += super::profile::reshape(p + delta - offset, self.eye_x) * profile;
        }
        world + self.head.transform_vector3(delta * 0.001)
    }

    fn features(&self, p: Vec3, lid: bool, lag: Vec3) -> Vec3 {
        let s = self.style;
        let x = p.x.abs();
        let down = -p.y;
        let front = smoothstep01((p.z + 54.) / 62.);
        let lower = smoothstep01((down - 6.) / 99.);
        let neck = 1. - smoothstep01((down - 103.) / 59.);
        let mut d = Vec3::ZERO;
        // Shorten the suborbital distance, maintaining a continuous falloff
        // under the chin so the head stays joined to the neck.
        d.y = s.compact * (-6. + 18. * lower) * neck * smoothstep01((93. - p.y) / 68.);
        // Blend the mandibular arc into the temple without a notch at
        // the masseter or a second contour under the tip of the chin.
        let jaw = smoothstep01((down - 15.) / 52.);
        let point = smoothstep01((down - 53.) / 46.);
        d.x = -p.x * s.taper * (0.10 * jaw + 0.19 * point) * neck;
        d.y += s.taper * (4.2 + 3. * smoothstep01(x / 19.)) * bell((down - 103.) / 16.);
        // The outer cheek turns in below the orbit. Keep the canthi and
        // centre of the face fixed while rounding the lateral mandibular arc.
        let arc = s.oval * smoothstep01((down + 33.) / 76.) * neck;
        let lateral = smoothstep01((x - 15.) / 51.);
        let rim = smoothstep01((x - 44.) / 28.);
        d.x -= p.x * arc * (0.155 * rim + 0.052 * lateral);
        d.y += arc * 3.7 * lateral * bell((down - 72.) / 27.);
        // Roll the underside up towards the chin. A continuous falloff
        // keeps the lip line and the throat stable through a jaw opening.
        let tip_arc = smoothstep01((down - 44.) / 59.) * (1. - 0.56 * lateral);
        let round = 1.9 * bell(x / 15.) - 1.7 * bell((x - 32.) / 13.);
        d.y += arc * (8.4 * tip_arc + round * bell((down - 94.) / 19.));
        let face = smoothstep01((p.z - 42.) / 38.);
        let mouth = bell((down - 62.) / 14.) * bell(x / 27.);
        // A small raised nose tip, shallow vermilion and a smooth chin plane.
        let nose = bell((down - 35.) / 13.) * bell(x / 14.);
        let tip = bell((down - 33.) / 5.5) * bell(x / 6.);
        d.z += face
            * s.relief
            * (1.6 * tip
                - 3.7 * nose
                - 2.6 * mouth
                - 4.1 * bell((down - 46.) / 23.) * bell((x - 44.) / 29.)
                - 1.8 * bell((down - 39.) / 6.) * bell((x - 11.) / 6.)
                + 1.8 * bell((down - 84.) / 13.) * bell(x / 24.));
        // Widen the vertical aperture in head space. Using the same map on
        // both sides of the cornea preserves the eyelid depth ordering.
        let dy = p.y - self.eye_y;
        let dx = x - self.eye_x;
        let orbit = bell(dx / 30.) * bell(dy / 23.) * smoothstep01((p.z - 24.) / 30.);
        d.y += s.round_eyes * 0.305 * dy * orbit;
        d.z += s.round_eyes * 1.7 * orbit;
        if lid {
            let close = self.blink[usize::from(p.x < 0.)];
            let follow = self.pitch * (0.085 + 0.10 * smoothstep01((dy + 9.) / 16.));
            d.y += s.round_eyes * follow * orbit * (1. - close);
        }
        let cheek = bell((x - 44.) / 22.) * bell((down - 40.) / 18.);
        d += lag * face * (cheek + 0.26 * mouth);
        d * front
    }
}
