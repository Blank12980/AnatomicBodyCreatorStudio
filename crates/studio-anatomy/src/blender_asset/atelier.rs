//! Editable assembly over the existing skeleton. Ids are shared between
//! picking, posed geometry, the inspector and labelled glTF nodes.
use super::CausalDeformParams;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Motif {
    #[default]
    Blossom,
    Star,
    Diamond,
    Crescent,
    /// A plain dark pupil.
    Round,
    /// The upright slit of cats and dragons.
    Slit,
}
impl Motif {
    pub const ALL: [Self; 6] = [
        Self::Blossom,
        Self::Star,
        Self::Diamond,
        Self::Crescent,
        Self::Round,
        Self::Slit,
    ];
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Garment {
    Jacket,
    Skirt,
    Hat,
    SleeveLeft,
    BootLeft,
    SleeveRight,
    BootRight,
}
impl Garment {
    pub const ALL: [Self; 7] = [
        Self::Jacket,
        Self::Skirt,
        Self::Hat,
        Self::SleeveLeft,
        Self::BootLeft,
        Self::SleeveRight,
        Self::BootRight,
    ];
    pub const fn id(self) -> u32 {
        200 + self as u32
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Digit {
    Thumb,
    Index,
    Middle,
    Ring,
    Little,
}
impl Digit {
    pub const ALL: [Self; 5] = [
        Self::Thumb,
        Self::Index,
        Self::Middle,
        Self::Ring,
        Self::Little,
    ];
    pub const fn id(self, right: bool) -> u32 {
        if right {
            220 + self as u32
        } else {
            210 + self as u32
        }
    }
    pub const fn tip(self, right: bool) -> &'static str {
        let pair = match self {
            Self::Thumb => ["Thumb_03.L", "Thumb_03.R"],
            Self::Index => ["Index_03.L", "Index_03.R"],
            Self::Middle => ["Middle_03.L", "Middle_03.R"],
            Self::Ring => ["Ring_03.L", "Ring_03.R"],
            Self::Little => ["Little_03.L", "Little_03.R"],
        };
        pair[right as usize]
    }
    pub const fn second(self, right: bool) -> &'static str {
        let pair = match self {
            Self::Thumb => ["Thumb_02.L", "Thumb_02.R"],
            Self::Index => ["Index_02.L", "Index_02.R"],
            Self::Middle => ["Middle_02.L", "Middle_02.R"],
            Self::Ring => ["Ring_02.L", "Ring_02.R"],
            Self::Little => ["Little_02.L", "Little_02.R"],
        };
        pair[right as usize]
    }
    pub const fn bone(self, right: bool) -> &'static str {
        let pair = match self {
            Self::Thumb => ["Thumb_02.L", "Thumb_02.R"],
            Self::Index => ["Index_01.L", "Index_01.R"],
            Self::Middle => ["Middle_01.L", "Middle_01.R"],
            Self::Ring => ["Ring_01.L", "Ring_01.R"],
            Self::Little => ["Little_01.L", "Little_01.R"],
        };
        pair[right as usize]
    }
}
pub const fn bracelet_id(right: bool) -> u32 {
    if right {
        225
    } else {
        215
    }
}

/// Rings and ribbons that belong to the sculpted hair, not to an outfit.
pub const HAIR_TIES: u32 = 207;

/// The part of the body that a surface covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Region {
    Trunk,
    /// The upper thigh where it belongs to the outline of the hips.
    Hip,
    Leg(usize),
    Arm(usize),
    Sleeve(usize),
    /// Loose cloth over the trunk. It gives way to an arm.
    Drape,
    Head,
    Nowhere,
}

impl Region {
    /// Clothes of the closet are soft, the costumes hold their shape.
    pub(super) const fn is_soft(id: u32) -> bool {
        matches!(id, 270..=276 | 282..=284)
    }

    /// Where a garment lies, for those thick enough to matter to an arm.
    pub(super) fn of_part(id: u32) -> Option<Self> {
        match id {
            200 | 201 => Some(Self::Trunk),
            203 => Some(Self::Sleeve(0)),
            205 => Some(Self::Sleeve(1)),
            204 => Some(Self::Leg(0)),
            206 => Some(Self::Leg(1)),
            270 | 273 | 276 => Some(Self::Trunk),
            271 => Some(Self::Sleeve(0)),
            272 => Some(Self::Sleeve(1)),
            274 | 282 => Some(Self::Leg(0)),
            275 | 283 => Some(Self::Leg(1)),
            _ => None,
        }
    }
}

/// A stable slot name and the reference joint. The joint is a fitting
/// landmark, not a rigid parent for a multi-joint garment.
pub fn slot(id: u32) -> Option<(&'static str, &'static str)> {
    let item = match id {
        200 => ("Jacket", "Spine"),
        201 => ("Skirt", "Hips"),
        202 => ("Hat", "Head"),
        203 => ("Sleeve.L", "UpperArm.L"),
        204 => ("Boot.L", "Foot.L"),
        205 => ("Sleeve.R", "UpperArm.R"),
        206 => ("Boot.R", "Foot.R"),
        HAIR_TIES => ("Hair.Ties", "Head"),
        270 => ("Top", "Spine"),
        271 => ("Top.Sleeve.L", "UpperArm.L"),
        272 => ("Top.Sleeve.R", "UpperArm.R"),
        273 => ("Bottom", "Hips"),
        274 => ("Bottom.Leg.L", "UpperLeg.L"),
        275 => ("Bottom.Leg.R", "UpperLeg.R"),
        276 => ("Skirt.Closet", "Hips"),
        277 => ("Shoe.L", "Foot.L"),
        278 => ("Shoe.R", "Foot.R"),
        279 => ("Headwear", "Head"),
        280 => ("Wrist.L", "LowerArm.L"),
        281 => ("Wrist.R", "LowerArm.R"),
        282 => ("Sock.L", "Foot.L"),
        283 => ("Sock.R", "Foot.R"),
        284 => ("Base", "Hips"),
        215 => ("Bracelet.L", "Hand.L"),
        225 => ("Bracelet.R", "Hand.R"),
        230..=234 | 240..=244 => {
            let right = id >= 240;
            let i = (id % 10) as usize;
            let names = [
                [
                    "Nail.Thumb.L",
                    "Nail.Index.L",
                    "Nail.Middle.L",
                    "Nail.Ring.L",
                    "Nail.Little.L",
                ],
                [
                    "Nail.Thumb.R",
                    "Nail.Index.R",
                    "Nail.Middle.R",
                    "Nail.Ring.R",
                    "Nail.Little.R",
                ],
            ];
            (names[right as usize][i], Digit::ALL[i].tip(right))
        }
        210..=214 | 220..=224 | 250..=254 | 260..=264 => {
            let right = matches!(id,220..=224|260..=264);
            let i = (id % 10) as usize;
            let names = [
                [
                    "Ring.Thumb.L",
                    "Ring.Index.L",
                    "Ring.Middle.L",
                    "Ring.Ring.L",
                    "Ring.Little.L",
                ],
                [
                    "Ring.Thumb.R",
                    "Ring.Index.R",
                    "Ring.Middle.R",
                    "Ring.Ring.R",
                    "Ring.Little.R",
                ],
            ];
            (
                names[right as usize][i],
                if id >= 250 {
                    Digit::ALL[i].second(right)
                } else {
                    Digit::ALL[i].bone(right)
                },
            )
        }
        _ => return None,
    };
    Some(item)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Inlay {
    #[default]
    Jade,
    Garnet,
    Moonstone,
    Onyx,
}
impl Inlay {
    pub const ALL: [Self; 4] = [Self::Jade, Self::Garnet, Self::Moonstone, Self::Onyx];
    pub const fn color(self) -> [f32; 3] {
        match self {
            Self::Jade => [0.032, 0.55, 0.48],
            Self::Garnet => [0.66, 0.018, 0.045],
            Self::Moonstone => [0.36, 0.52, 0.98],
            Self::Onyx => [0.018, 0.009, 0.037],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hand {
    pub rings: [bool; 5],
    pub second: bool,
    pub polish: bool,
    pub bracelet: bool,
    pub inlay: Inlay,
    pub silver: bool,
    pub band: f32,
    pub position: f32,
    pub gem: f32,
}
impl Default for Hand {
    fn default() -> Self {
        Self {
            rings: [false; 5],
            second: false,
            polish: false,
            bracelet: false,
            inlay: Inlay::Jade,
            silver: false,
            band: 0.45,
            position: 0.5,
            gem: 0.55,
        }
    }
}
impl Hand {
    pub fn active(self) -> bool {
        self.polish || self.bracelet || self.rings.contains(&true)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Wardrobe {
    /// Separates worn over an existing base outfit. The full Astra option
    /// supplies all seven slots even when no extra pieces have been selected.
    pub pieces: [bool; 7],
    /// Separates come from the painted costume instead of Astra.
    pub painted: bool,
    pub hands: [Hand; 2],
    pub ceremonial: bool,
    pub trim: Inlay,
    pub silver: bool,
    pub hem: f32,
    pub flare: f32,
    pub tails: f32,
}
impl Wardrobe {
    pub fn wearing(self, style: u8, piece: Garment) -> bool {
        matches!(
            style,
            CausalDeformParams::ASTRA | CausalDeformParams::COUTURE
        ) || self.pieces[piece as usize]
    }

    /// Whether any part of the costume is worn over that base outfit.
    pub fn is_worn(self, style: u8) -> bool {
        Garment::ALL.iter().any(|&g| self.wearing(style, g))
    }

    /// Whether what is worn comes from the painted costume.
    pub fn is_painted(self, style: u8) -> bool {
        match style {
            CausalDeformParams::COUTURE => true,
            CausalDeformParams::ASTRA => false,
            _ => self.painted && self.is_worn(style),
        }
    }
    pub fn hash(self, mut hash: u32) -> u32 {
        let mut mix = |v| hash = super::fnv1a_f32(hash, v);
        for v in self.pieces {
            mix(f32::from(v));
        }
        for v in [
            self.hem,
            self.flare,
            self.tails,
            f32::from(self.ceremonial),
            f32::from(self.painted),
            self.trim as u8 as f32,
            f32::from(self.silver),
        ] {
            mix(v);
        }
        for h in self.hands {
            for v in h.rings {
                mix(f32::from(v));
            }
            for v in [
                f32::from(h.second),
                f32::from(h.polish),
                f32::from(h.bracelet),
                f32::from(h.silver),
                h.inlay as u8 as f32,
                h.position,
                h.band,
                h.gem,
            ] {
                mix(v);
            }
        }
        hash
    }
}
impl CausalDeformParams {
    pub fn wears(&self, piece: Garment) -> bool {
        self.wardrobe.wearing(self.outfit_style, piece)
    }
    /// Puts on a whole outfit and takes off the separates.
    pub fn choose_outfit(&mut self, style: u8) {
        self.outfit_style = style;
        self.wardrobe.pieces = [false; 7];
        match style {
            Self::COUTURE => self.wardrobe.painted = true,
            Self::ASTRA => self.wardrobe.painted = false,
            _ => {}
        }
    }

    /// Swaps the cut of the costume or of the separates being worn.
    pub fn toggle_cut(&mut self) {
        let painted = !self.wardrobe.painted;
        self.wardrobe.painted = painted;
        if matches!(self.outfit_style, Self::ASTRA | Self::COUTURE) {
            self.outfit_style = if painted { Self::COUTURE } else { Self::ASTRA };
        } else if self.wardrobe.pieces.contains(&true) {
            self.outfit_style = if painted { 1 } else { Self::BLACK_UNDERWEAR };
        }
    }

    pub fn toggle_piece(&mut self, piece: Garment) {
        // A full costume splits into separates over its own base layer. They
        // are not cut to go over the clothes of the closet.
        let base = |painted| if painted { 1 } else { Self::BLACK_UNDERWEAR };
        if matches!(self.outfit_style, Self::CLOSET | Self::LINEA) {
            self.outfit_style = base(self.wardrobe.painted);
        }
        if matches!(self.outfit_style, Self::ASTRA | Self::COUTURE) {
            self.wardrobe.pieces = [true; 7];
            self.wardrobe.painted = self.outfit_style == Self::COUTURE;
            self.outfit_style = base(self.wardrobe.painted);
        }
        let enabled = &mut self.wardrobe.pieces[piece as usize];
        *enabled = !*enabled;
        let painted = self.wardrobe.painted;
        if self.wardrobe.pieces == [true; 7] && self.outfit_style == base(painted) {
            self.outfit_style = if painted { Self::COUTURE } else { Self::ASTRA };
            self.wardrobe.pieces = [false; 7];
        }
    }

    /// A composition assembled from the same independent controls as the UI.
    #[must_use]
    pub fn camellia() -> Self {
        let mut p = Self::astra();
        // A light silhouette with a short trunk, long legs and a relaxed stance.
        p.hip_tilt_deg = 0.;
        p.spine_arch_deg = 1.;
        p.shoulder_abduction_deg = -4.;
        p.shoulder_width = -0.31;
        p.ribcage_width = -0.23;
        p.neck_length = 0.15;
        p.torso_length = -0.39;
        p.waist_width = -0.17;
        p.pelvis_width = -0.18;
        p.arm_length = -0.40;
        p.hand_size = -0.44;
        p.leg_length = 0.27;
        p.foot_size = -0.32;
        p.stance_in = 0.99;
        p.limb_taper = 0.72;
        p.muscle_mass = -0.10;
        p.core_muscle = 0.;
        p.leg_muscle = -0.09;
        p.glute_muscle = 0.;
        p.body_fat = 0.;
        p.thigh_fat = 0.;
        p.glute_volume = 0.05;
        p.glute_width = -0.03;
        p.hip_roundness = 0.08;
        p.bust_size = -0.28;

        // Broad temples, round cheeks and a small, softly tapered chin.
        p.head_size = 0.77;
        p.head_width = 0.14;
        p.head_elongation = -0.045;
        p.jaw_width = -0.055;
        p.chin_length = 0.;
        p.face.cheek_fullness = 0.12;
        p.face.jaw_angle = -0.16;
        p.face.eye_spacing = 0.63;
        p.face.eye_size = 0.37;
        p.face.iris_size = 0.44;
        p.face.eye_openness = 0.245;
        p.face.eye_slant = 0.09;
        p.face.nose_projection = -0.23;
        p.face.nose_asymmetry = 0.;
        p.face.mouth_height = 0.38;
        p.face.mouth_protrusion = -0.24;
        p.face.mouth_corners = 0.33;
        p.face.brow_tilt = -0.24;
        p.face.chin_projection = -0.18;
        p.portrait.profile = 1.;
        p.portrait.oval = 0.86;
        p.face.mouth_width = -0.72;
        p.face.brow_height = -0.28;
        p.face_detail.face_realism_shading = 0.;
        p.portrait.compact = 1.;
        p.portrait.taper = 0.735;
        p.portrait.round_eyes = 0.84;
        (p.design.drawn, p.design.adult) = (true, false);
        p.eye_hue_deg = 4.;
        p.hair_color_linear = [0.064, 0.026, 0.038, 1.];
        p.outfit_color_linear = [0.035, 0.014, 0.031, 1.];
        p.wardrobe = Wardrobe {
            ceremonial: true,
            trim: Inlay::Garnet,
            hem: 0.45,
            tails: 0.93,
            flare: 0.45,
            hands: [
                Hand {
                    rings: [false, true, true, false, true],
                    inlay: Inlay::Garnet,
                    bracelet: true,
                    polish: true,
                    ..Hand::default()
                },
                Hand {
                    rings: [true, true, true, false, false],
                    polish: true,
                    silver: true,
                    inlay: Inlay::Onyx,
                    ..Hand::default()
                },
            ],
            ..Wardrobe::default()
        };
        p
    }
}
