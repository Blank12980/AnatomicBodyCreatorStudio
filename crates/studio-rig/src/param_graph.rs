use serde::{Deserialize, Serialize};
use studio_schema::{CharacterGender, LimbState, StyleProfile};

const fn default_scale_one() -> f32 {
    1.0
}
const fn default_limb_presence() -> [LimbState; 4] {
    [LimbState::Full; 4]
}

/// Style-specific calibration curves layered cleanly over the single anatomical core.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProportionCurve {
    pub default_head_ratio: f32,
    pub head_width_scale: f32,
    pub torso_slender_scale: f32,
    pub shin_length_bias: f32,
    pub waist_taper_bias: f32,
    pub rib_depth_scale: f32,
}

impl ProportionCurve {
    #[must_use]
    pub const fn for_style(style: StyleProfile) -> Self {
        match style {
            StyleProfile::Anime => Self {
                default_head_ratio: 7.0,
                head_width_scale: 1.12,
                torso_slender_scale: 0.92,
                shin_length_bias: 1.05,
                waist_taper_bias: 0.92,
                rib_depth_scale: 0.88,
            },
            StyleProfile::Real => Self {
                default_head_ratio: 7.75,
                head_width_scale: 0.95,
                torso_slender_scale: 1.0,
                shin_length_bias: 1.0,
                waist_taper_bias: 1.0,
                rib_depth_scale: 1.0,
            },
        }
    }
}

/// Non-destructive versioned parameter graph driving skeleton, muscles, skin, hair, and outfit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParamGraph {
    pub version: u32,
    pub name: String,
    pub style: StyleProfile,
    /// Total character height in meters (`1.35..2.10`).
    pub height_m: f32,
    /// Height divided by head height (`5.5..8.5`).
    pub head_ratio: f32,
    /// Acromion-to-acromion shoulder breadth in meters (`0.26..0.54`).
    pub shoulder_width_m: f32,
    /// Chest front-to-back depth in meters (`0.15..0.34`).
    pub chest_depth_m: f32,
    /// Waist circumference in meters (`0.48..0.95`).
    pub waist_m: f32,
    /// Pelvis/hip breadth in meters (`0.24..0.48`).
    pub hip_width_m: f32,
    /// Leg length fraction of total height (`0.44..0.54`).
    pub leg_length_ratio: f32,
    /// Arm length multiplier (`0.85..1.15`).
    pub arm_length_ratio: f32,
    /// Natural S-curve posture intensity (`0.0..1.5`).
    pub spine_curve: f32,
    /// Muscle volume scale (`0.6..1.5`).
    pub muscle_mass: f32,
    /// Character archetype preset (`Female` / `Male`).
    #[serde(default)]
    pub gender: CharacterGender,
    /// Skull horizontal width scale (`0.75..1.35`).
    #[serde(default = "default_scale_one")]
    pub head_width_scale: f32,
    /// Lower jaw width scale (`0.75..1.35`).
    #[serde(default = "default_scale_one")]
    pub jaw_width_scale: f32,
    /// Foot length/size scale (`0.70..1.45`).
    #[serde(default = "default_scale_one")]
    pub foot_size_scale: f32,
    /// L1 limb presence `[LeftArm, RightArm, LeftLeg, RightLeg]`.
    #[serde(default = "default_limb_presence")]
    pub limb_presence: [LimbState; 4],
}

impl Default for ParamGraph {
    fn default() -> Self {
        Self::new_for_style(StyleProfile::Anime)
    }
}

impl ParamGraph {
    #[must_use]
    pub fn new_for_style(style: StyleProfile) -> Self {
        let curve = ProportionCurve::for_style(style);
        Self {
            version: 1,
            name: format!("default_{}", style.label().to_ascii_lowercase()),
            style,
            height_m: 1.65,
            head_ratio: curve.default_head_ratio,
            shoulder_width_m: 0.38,
            chest_depth_m: 0.21 * curve.rib_depth_scale,
            waist_m: 0.64 * curve.waist_taper_bias,
            hip_width_m: 0.33,
            leg_length_ratio: 0.495,
            arm_length_ratio: 1.0,
            spine_curve: 1.0,
            muscle_mass: 1.0,
            gender: CharacterGender::Female,
            head_width_scale: 1.0,
            jaw_width_scale: 1.0,
            foot_size_scale: 1.0,
            limb_presence: [LimbState::Full; 4],
        }
    }

    /// Applies baseline skeletal dimensions for the selected gender archetype.
    pub fn apply_gender_preset(&mut self, gender: CharacterGender) {
        self.gender = gender;
        match gender {
            CharacterGender::Female => {
                self.height_m = 1.68;
                self.shoulder_width_m = 0.36;
                self.hip_width_m = 0.35;
                self.waist_m = 0.62;
                self.chest_depth_m = 0.20;
            }
            CharacterGender::Male => {
                self.height_m = 1.82;
                self.shoulder_width_m = 0.44;
                self.hip_width_m = 0.34;
                self.waist_m = 0.76;
                self.chest_depth_m = 0.24;
            }
        }
        self.clamp_in_place();
    }

    /// Switches proportion style (`Anime <-> Real`) without discarding user edits.
    pub fn switch_style(&mut self, next: StyleProfile) {
        if self.style != next {
            self.style = next;
            self.version += 1;
        }
    }

    /// Clamps every parameter to valid anatomical bounds to guarantee finite non-degenerate output.
    pub fn clamp_in_place(&mut self) {
        self.height_m = self.height_m.clamp(1.35, 2.10);
        self.head_ratio = self.head_ratio.clamp(5.5, 8.5);
        self.shoulder_width_m = self.shoulder_width_m.clamp(0.26, 0.54);
        self.chest_depth_m = self.chest_depth_m.clamp(0.14, 0.34);
        self.waist_m = self.waist_m.clamp(0.48, 0.95);
        self.hip_width_m = self.hip_width_m.clamp(0.24, 0.48);
        self.leg_length_ratio = self.leg_length_ratio.clamp(0.44, 0.54);
        self.arm_length_ratio = self.arm_length_ratio.clamp(0.85, 1.15);
        self.spine_curve = self.spine_curve.clamp(0.0, 1.5);
        self.muscle_mass = self.muscle_mass.clamp(0.6, 1.5);
        self.head_width_scale = self.head_width_scale.clamp(0.75, 1.35);
        self.jaw_width_scale = self.jaw_width_scale.clamp(0.75, 1.35);
        self.foot_size_scale = self.foot_size_scale.clamp(0.70, 1.45);
    }

    #[must_use]
    pub const fn curve(&self) -> ProportionCurve {
        ProportionCurve::for_style(self.style)
    }

    #[must_use]
    pub fn head_height_m(&self) -> f32 {
        self.height_m / self.head_ratio.clamp(5.5, 8.5)
    }

    #[must_use]
    pub const fn parameter_count(&self) -> usize {
        15
    }

    pub fn to_ron_string(&self) -> Result<String, ron::Error> {
        ron::to_string(self)
    }

    pub fn from_ron_str(s: &str) -> Result<Self, ron::error::SpannedError> {
        let mut g: Self = ron::from_str(s)?;
        g.clamp_in_place();
        Ok(g)
    }

    pub fn to_toml_string(&self) -> Result<String, toml::ser::Error> {
        toml::to_string(self)
    }

    pub fn from_toml_str(s: &str) -> Result<Self, toml::de::Error> {
        let mut g: Self = toml::from_str(s)?;
        g.clamp_in_place();
        Ok(g)
    }
}
