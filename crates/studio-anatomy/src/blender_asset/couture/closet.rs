//! Everyday clothes for every mannequin: tops, bottoms, shoes, socks,
//! headwear and jewellery for the wrists. Garments are cut from the skin like
//! real patterns, sewn along their seams and draped over the posed figure
//! again in every frame, so one catalogue fits any body in any motion.
//! Everything on a hanger combines with everything else.
use super::super::astra::Fitting;
use super::super::hair::{HairDesign, Haircut};
use super::super::{fnv1a_f32, joined, CausalDeformParams, EvaluatedSculptedSubmesh};
use super::{Vec2, Vec3};
use pattern::Garment;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

mod cut;
mod dents;
mod drape;
mod draw;
mod hats;
mod hull;
mod measure;
pub(super) mod paint;
mod pattern;
mod sewn;
mod shoes;
mod skirt;
mod suit;
#[cfg(test)]
mod tests;
mod trims;
mod wrist;

pub(in crate::blender_asset) use cut::Hangers;
pub(in crate::blender_asset) use hats::Crown;
pub(in crate::blender_asset) use suit::suit;

macro_rules! rack {
    ($(#[$doc:meta])* $name:ident { $first:ident, $($item:ident),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
        #[repr(u8)]
        pub enum $name {
            #[default]
            $first,
            $($item),+
        }
        impl $name {
            pub const ALL: &'static [Self] = &[Self::$first, $(Self::$item),+];
        }
    };
}

rack!(Top {
    None,
    Tank,
    Tee,
    Sweater,
    Cardigan,
    Hoodie,
});
rack!(Bottom {
    None,
    Shorts,
    PleatedSkirt,
    LongSkirt,
    Jeans,
    WidePants,
    Leggings,
});
rack!(Shoes {
    None,
    Sneakers,
    HighTops,
    Loafers,
    Boots,
});
rack!(Socks {
    None,
    Crew,
    Knee,
    Thigh,
});
rack!(Headwear {
    None,
    Cap,
    Beanie,
    Beret,
    Bucket,
});
rack!(Wrist {
    None,
    Beads,
    Bangles,
    Watch,
    Band,
});
rack!(
    /// Drawing on the cloth of a top or a bottom.
    Print {
        Plain,
        Stripes,
        Plaid,
        Emblem,
    }
);
rack!(
    /// What a colour of the catalogue is used for.
    Dye {
        Top,
        Trim,
        Bottom,
        Shoes,
        Hat,
        Base,
    }
);

/// One measure of the clothes, see the sliders of [`Closet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClosetMeasure {
    Fit,
    Length,
    Sleeves,
    Ease,
    Drop,
}

impl ClosetMeasure {
    pub const ALL: [Self; 5] = [
        Self::Fit,
        Self::Length,
        Self::Sleeves,
        Self::Ease,
        Self::Drop,
    ];
}

impl Bottom {
    pub fn is_skirt(self) -> bool {
        matches!(self, Self::PleatedSkirt | Self::LongSkirt)
    }
}

/// What hangs on the figure. Sliders count from the designed cut: zero is the
/// garment as it comes from the hanger.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Closet {
    pub top: Top,
    pub bottom: Bottom,
    pub shoes: Shoes,
    pub socks: Socks,
    pub hat: Headwear,
    /// Left and right wrist.
    pub wrists: [Wrist; 2],
    /// Width of the top, from close-fitting to oversize.
    pub fit: f32,
    pub length: f32,
    pub sleeves: f32,
    /// Width of the trousers, or flare of the skirt.
    pub ease: f32,
    /// Length of the trousers or of the skirt.
    pub drop: f32,
    /// The top goes under the waistband.
    pub tucked: bool,
    pub prints: [Print; 2],
    /// Linear colours in the order of [`Dye`].
    pub dyes: [[f32; 3]; 6],
}

impl Default for Closet {
    fn default() -> Self {
        Self::outfit(Outfit::Casual)
    }
}

rack!(
    /// Ready combinations to start from.
    Outfit {
        Casual,
        Street,
        Cozy,
        Smart,
        Active,
        Evening,
    }
);

/// Linear colour from display `0xRRGGBB`.
pub(in crate::blender_asset) const fn dye(rgb: u32) -> [f32; 3] {
    // Exact for the ends, within a percent in between, and constant.
    const fn one(v: u32) -> f32 {
        let x = v as f32 / 255.0;
        x * (x * (x * 0.305_306_01 + 0.682_171_1) + 0.012_522_878)
    }
    [
        one((rgb >> 16) & 255),
        one((rgb >> 8) & 255),
        one(rgb & 255),
    ]
}

impl Closet {
    /// Fabrics offered next to the free colour sliders.
    pub const FABRICS: [[f32; 3]; 12] = [
        dye(0xf4f1ec),
        dye(0xd9cdbb),
        dye(0xa9b3bf),
        dye(0x3b4150),
        dye(0x1f2026),
        dye(0x5b4438),
        dye(0xb8434a),
        dye(0xe7a0a8),
        dye(0xe8b64c),
        dye(0x5f8f6b),
        dye(0x4f7fb8),
        dye(0x7a68b0),
    ];

    #[must_use]
    pub const fn dye(&self, of: Dye) -> [f32; 3] {
        self.dyes[of as usize]
    }

    #[must_use]
    pub fn outfit(kind: Outfit) -> Self {
        let plain = Self {
            top: Top::Tee,
            bottom: Bottom::Jeans,
            shoes: Shoes::Sneakers,
            socks: Socks::Crew,
            hat: Headwear::None,
            wrists: [Wrist::None; 2],
            fit: 0.0,
            length: 0.0,
            sleeves: 0.0,
            ease: 0.0,
            drop: 0.0,
            tucked: false,
            prints: [Print::Plain; 2],
            dyes: [
                dye(0xf4f1ec),
                dye(0xb8434a),
                dye(0x45597c),
                dye(0xf1eee8),
                dye(0x2a2d38),
                dye(0x2c2e38),
            ],
        };
        match kind {
            Outfit::Casual => Self {
                prints: [Print::Emblem, Print::Plain],
                wrists: [Wrist::Watch, Wrist::None],
                ..plain
            },
            Outfit::Street => Self {
                top: Top::Hoodie,
                bottom: Bottom::Shorts,
                shoes: Shoes::HighTops,
                hat: Headwear::Cap,
                fit: 0.6,
                wrists: [Wrist::None, Wrist::Band],
                dyes: [
                    dye(0x4f7fb8),
                    dye(0xf4f1ec),
                    dye(0x23262f),
                    dye(0xf4f1ec),
                    dye(0x23262f),
                    dye(0xe9e6e0),
                ],
                ..plain
            },
            Outfit::Cozy => Self {
                top: Top::Sweater,
                bottom: Bottom::LongSkirt,
                shoes: Shoes::Boots,
                hat: Headwear::Beret,
                prints: [Print::Plain, Print::Plaid],
                wrists: [Wrist::None, Wrist::Beads],
                dyes: [
                    dye(0xe9dcc6),
                    dye(0xa9684a),
                    dye(0x7a4a3c),
                    dye(0x4c3428),
                    dye(0x7c3338),
                    dye(0xe9e2d6),
                ],
                ..plain
            },
            Outfit::Smart => Self {
                top: Top::Cardigan,
                bottom: Bottom::PleatedSkirt,
                shoes: Shoes::Loafers,
                socks: Socks::Knee,
                wrists: [Wrist::Bangles, Wrist::None],
                prints: [Print::Plain, Print::Plaid],
                dyes: [
                    dye(0x3d4a68),
                    dye(0xe8c98c),
                    dye(0x515c78),
                    dye(0x3a2622),
                    dye(0x3d4a68),
                    dye(0xf4f1ec),
                ],
                ..plain
            },
            Outfit::Active => Self {
                top: Top::Tank,
                bottom: Bottom::Leggings,
                wrists: [Wrist::Band, Wrist::Watch],
                hat: Headwear::Cap,
                dyes: [
                    dye(0x3f8f8a),
                    dye(0xf4f1ec),
                    dye(0x2a2f3a),
                    dye(0x3f8f8a),
                    dye(0x2a2f3a),
                    dye(0x2a2f3a),
                ],
                ..plain
            },
            Outfit::Evening => Self {
                top: Top::Hoodie,
                bottom: Bottom::WidePants,
                hat: Headwear::Bucket,
                length: -0.8,
                wrists: [Wrist::Beads, Wrist::Bangles],
                dyes: [
                    dye(0x8f7fc4),
                    dye(0xf2d8e4),
                    dye(0x2b2a38),
                    dye(0xf0ecf4),
                    dye(0x2b2a38),
                    dye(0x2b2a38),
                ],
                ..plain
            },
        }
    }

    pub fn measure(&mut self, what: ClosetMeasure) -> &mut f32 {
        match what {
            ClosetMeasure::Fit => &mut self.fit,
            ClosetMeasure::Length => &mut self.length,
            ClosetMeasure::Sleeves => &mut self.sleeves,
            ClosetMeasure::Ease => &mut self.ease,
            ClosetMeasure::Drop => &mut self.drop,
        }
    }

    /// Whether something is worn that the measure changes.
    #[must_use]
    pub fn answers_to(&self, what: ClosetMeasure) -> bool {
        match what {
            ClosetMeasure::Fit => self.top != Top::None,
            // The waistband decides where a tucked top ends.
            ClosetMeasure::Length => self.top != Top::None && !(self.tucked && self.can_tuck()),
            ClosetMeasure::Sleeves => !matches!(self.top, Top::None | Top::Tank),
            // Leggings are a second skin.
            ClosetMeasure::Ease => !matches!(self.bottom, Bottom::None | Bottom::Leggings),
            ClosetMeasure::Drop => self.bottom != Bottom::None,
        }
    }

    /// Whether there is a top, and a waistband to tuck it in.
    #[must_use]
    pub fn can_tuck(&self) -> bool {
        self.top != Top::None && self.bottom != Bottom::None
    }

    /// Whether the colour is on something that is worn.
    #[must_use]
    pub fn shows(&self, dye: Dye) -> bool {
        match dye {
            Dye::Top => self.top != Top::None,
            Dye::Bottom => self.bottom != Bottom::None,
            Dye::Shoes => self.shoes != Shoes::None,
            Dye::Hat => self.hat != Headwear::None,
            Dye::Trim | Dye::Base => true,
        }
    }

    /// Every choice as a number, for change detection.
    pub fn values(&self) -> impl Iterator<Item = f32> + '_ {
        [
            f32::from(self.top as u8),
            f32::from(self.bottom as u8),
            f32::from(self.shoes as u8),
            f32::from(self.socks as u8),
            f32::from(self.hat as u8),
            f32::from(self.wrists[0] as u8),
            f32::from(self.wrists[1] as u8),
            self.fit,
            self.length,
            self.sleeves,
            self.ease,
            self.drop,
            f32::from(self.tucked),
            f32::from(self.prints[0] as u8),
            f32::from(self.prints[1] as u8),
        ]
        .into_iter()
        .chain(self.dyes.into_iter().flatten())
    }

    pub(in crate::blender_asset) fn hash(&self, seed: u32) -> u32 {
        self.values().fold(seed, fnv1a_f32)
    }

    /// Changes with everything that is drawn. The width of a garment is not.
    pub(super) fn paint_key(&self, seed: u32) -> u32 {
        let plain = Self {
            fit: 0.0,
            ease: 0.0,
            wrists: [Wrist::None; 2],
            sleeves: if self.wrists == [Wrist::None; 2] {
                self.sleeves
            } else {
                // Jewellery shortens the sleeves.
                self.sleeves - 4.0
            },
            ..*self
        };
        plain.hash(seed)
    }
}

/// Ids shared by picking, the inspector and exported nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub(in crate::blender_asset) enum Part {
    Top = 270,
    SleeveLeft,
    SleeveRight,
    Bottom,
    LegLeft,
    LegRight,
    Skirt,
    ShoeLeft,
    ShoeRight,
    Hat,
    WristLeft,
    WristRight,
    SockLeft,
    SockRight,
    Base,
}

/// Everything worn from the catalogue, fitted to the posed skin.
pub(in crate::blender_asset) struct Dressed {
    pub pieces: Vec<EvaluatedSculptedSubmesh>,
    /// Faces of the control mesh of the skin that the clothes hide. They are
    /// not drawn, so they cannot show through in any motion.
    pub covered: Arc<Vec<bool>>,
    /// Lines from the waist to the hem of a skirt, on which it can swing.
    pub chains: Vec<[Vec3; 5]>,
}

pub(in crate::blender_asset) fn dress(model: &Fitting, p: &CausalDeformParams) -> Option<Dressed> {
    let closet = p.closet()?;
    let rack = model.asset.hangers.rack(model.asset, model.skin, p)?;
    let body = &drape::Body::new(model, closet, &rack)?;
    let parts = std::thread::scope(|s| {
        // Every piece is made on its own, unless it lies on another one: long
        // trousers fall on the shoes, a top hangs over the trousers.
        let over = body.trousers.is_some() && !closet.tucked;
        let waits = |ready: &&Arc<cut::Ready>| match ready.garment {
            Garment::Legs(_) => true,
            Garment::Top(_) => over,
            Garment::Base(_) | Garment::Socks(_) => false,
        };
        let (mut late, early): (Vec<_>, Vec<_>) = rack.garments.iter().partition(waits);
        late.sort_by_key(|ready| matches!(ready.garment, Garment::Top(_)));
        let mut work: Vec<_> = early
            .into_iter()
            .map(|ready| s.spawn(|| body.sew(ready)))
            .collect();
        work.push(s.spawn(|| body.skirt()));
        work.push(s.spawn(|| hats::wear(model, p)));
        for side in [0, 1] {
            work.push(s.spawn(move || body.wrist(side, p)));
        }
        let shoes = [0, 1].map(|side| s.spawn(move || body.shoe(side, p)));
        let mut parts = sewn::Parts::new();
        if body.trousers.is_some_and(|legs| legs.is_long()) {
            parts.extend(shoes.into_iter().flat_map(joined));
            body.rest_on(&parts);
        } else {
            work.extend(shoes);
        }
        for ready in late {
            if matches!(ready.garment, Garment::Top(_)) {
                body.cover(&parts);
            }
            parts.extend(body.sew(ready));
        }
        parts.extend(work.into_iter().flat_map(joined));
        parts
    });
    let mut cloths: Vec<_> = parts.into_iter().collect();
    cloths.sort_unstable_by_key(|(part, _)| *part as u32);
    let sewn = cloths.into_iter();
    Some(Dressed {
        pieces: sewn
            .filter(|(_, cloth)| !cloth.indices.is_empty())
            .map(|(part, cloth)| cloth.finish(model.scale, part as u32))
            .collect(),
        covered: rack.covered.clone(),
        chains: body
            .bell
            .iter()
            .flat_map(|bell| bell.chains(model.scale))
            .collect(),
    })
}

impl CausalDeformParams {
    /// Clothes from the catalogue.
    pub const CLOSET: u8 = 6;

    /// The catalogue, when the figure is dressed from it.
    #[must_use]
    pub fn closet(&self) -> Option<&Closet> {
        (self.outfit_style == Self::CLOSET).then_some(&self.closet)
    }

    /// Puts on a ready combination.
    pub fn choose_closet(&mut self, kind: Outfit) {
        self.choose_outfit(Self::CLOSET);
        self.closet = Closet::outfit(kind);
    }

    /// A complete adult character in everyday clothes, with hair and eyes that
    /// suit them. Every part remains editable.
    #[must_use]
    pub fn everyday(kind: Outfit) -> Self {
        // Haircut, its colour, the colour of the ends with its reach and the
        // share of streaks, hue of the eyes.
        let (cut, hair, tips, fade, streaks, eyes) = match kind {
            Outfit::Casual => (Haircut::SleekBob, 1, 2, 0.0, 0.0, 28.0),
            Outfit::Street => (Haircut::Wolf, 6, 8, 0.45, 0.18, 205.0),
            Outfit::Cozy => (Haircut::Waves, 3, 4, 0.35, 0.0, 95.0),
            Outfit::Smart => (Haircut::Hime, 0, 10, 0.0, 0.0, 262.0),
            Outfit::Active => (Haircut::HighTail, 7, 4, 0.30, 0.0, 168.0),
            Outfit::Evening => (Haircut::Braid, 9, 8, 0.40, 0.12, 300.0),
        };
        let [r, g, b] = HairDesign::DYES[hair];
        let mut p = Self {
            hair_style: Self::DESIGNED_HAIR,
            hair: HairDesign {
                tip_color: HairDesign::DYES[tips],
                fade,
                streaks,
                ..HairDesign::haircut(cut)
            },
            hair_color_linear: [r, g, b, 1.0],
            eye_hue_deg: eyes,
            ..Self::mira()
        };
        p.choose_closet(kind);
        p
    }
}
