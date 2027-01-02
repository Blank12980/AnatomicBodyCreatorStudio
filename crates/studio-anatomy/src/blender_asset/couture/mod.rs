//! Illustrated characters: tailored garments, sculpted hair and drawn eyes
//! that share one painted atlas. Shape stays simple, the drawing carries the
//! detail, and the same atlas travels with the exported model.
use super::{CausalDeformParams, Vec2, Vec3};
use serde::{Deserialize, Serialize};

mod canvas;
pub mod closet;
pub(super) mod eyes;
pub(super) mod face;
mod features;
mod form;
pub(super) mod mouth;
mod nose;
mod ornament;
mod paint;
mod plate;
mod sewing;
pub(super) mod solid;
pub(super) mod tailor;
#[cfg(test)]
pub(super) mod tests;
pub(super) mod visage;

use canvas::{hex, Ink};
pub use paint::{Atlas, UNITS};
pub(super) use paint::{Dab, Tile};

/// Colour schemes. Cloth and hair choose theirs independently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Scheme {
    #[default]
    Peony,
    Lotus,
    Iris,
    Maple,
}

impl Scheme {
    pub const ALL: [Self; 4] = [Self::Peony, Self::Lotus, Self::Iris, Self::Maple];

    /// Representative cloth and hair swatches in display colour.
    pub fn swatches(self) -> [[f32; 3]; 2] {
        let p = self.palette();
        [p.cloth, p.hair].map(|c| [c[0], c[1], c[2]])
    }

    pub(super) fn palette(self) -> Palette {
        match self {
            Self::Peony => Palette {
                cloth: hex(0x4b3b3f),
                deep: hex(0x2a2022),
                stitch: hex(0x8d6b63),
                lining: hex(0x2f2325),
                accent: hex(0xa32c25),
                cream: hex(0xdccfb8),
                muted: hex(0x74605a),
                metal: [hex(0xf6e8bd), hex(0xc6a878), hex(0x7d684b)],
                stocking: hex(0xd9d8dc),
                tassel: hex(0x2f2c52),
                bloom: hex(0xc43a2d),
                hair: hex(0x6f585f),
                hair_light: hex(0x8d7178),
                hair_dark: hex(0x452a31),
                hair_tip: hex(0x93363a),
            },
            Self::Lotus => Palette {
                cloth: hex(0xe4e8e6),
                deep: hex(0x2c5963),
                stitch: hex(0x6fa8a8),
                lining: hex(0x24505b),
                accent: hex(0x3fa79f),
                cream: hex(0xf3efe2),
                muted: hex(0x5f929a),
                metal: [hex(0xfaf6e6), hex(0xcfc3a0), hex(0x85795c)],
                stocking: hex(0xf1f2f0),
                tassel: hex(0x2f8f96),
                bloom: hex(0xe88fa6),
                hair: hex(0xcfdcdf),
                hair_light: hex(0xf0f6f5),
                hair_dark: hex(0x8ba6b0),
                hair_tip: hex(0x4aa5a8),
            },
            Self::Iris => Palette {
                cloth: hex(0x3b3868),
                deep: hex(0x211e42),
                stitch: hex(0x8b83c9),
                lining: hex(0x2a2553),
                accent: hex(0x8a5fd0),
                cream: hex(0xe7e0f6),
                muted: hex(0x6a62a6),
                metal: [hex(0xfdeee2), hex(0xd6a993), hex(0x885f5c)],
                stocking: hex(0x35325f),
                tassel: hex(0x7a55c4),
                bloom: hex(0x9a74e6),
                hair: hex(0x4a4a7e),
                hair_light: hex(0x7175ac),
                hair_dark: hex(0x2c2a55),
                hair_tip: hex(0xa58be0),
            },
            Self::Maple => Palette {
                cloth: hex(0x7f2f2b),
                deep: hex(0x3b1c21),
                stitch: hex(0xd29a5c),
                lining: hex(0x4a1f24),
                accent: hex(0xd9742c),
                cream: hex(0xf5e3c0),
                muted: hex(0xa05a3c),
                metal: [hex(0xffeeb4), hex(0xd9a94f), hex(0x8b6129)],
                stocking: hex(0xf2e8da),
                tassel: hex(0xb9382c),
                bloom: hex(0xe88a34),
                hair: hex(0xc9935d),
                hair_light: hex(0xecc189),
                hair_dark: hex(0x8a5438),
                hair_tip: hex(0xb2452f),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Pattern {
    #[default]
    Scroll,
    Lotus,
    Cloud,
}

impl Pattern {
    pub const ALL: [Self; 3] = [Self::Scroll, Self::Lotus, Self::Cloud];
}

/// Painted colours, all in display space.
#[derive(Clone, Copy)]
pub(super) struct Palette {
    cloth: Ink,
    deep: Ink,
    stitch: Ink,
    lining: Ink,
    accent: Ink,
    cream: Ink,
    muted: Ink,
    /// Light, body and shadow of the metal trims.
    metal: [Ink; 3],
    stocking: Ink,
    tassel: Ink,
    bloom: Ink,
    hair: Ink,
    hair_light: Ink,
    hair_dark: Ink,
    hair_tip: Ink,
}

impl Palette {
    /// Every colour, for change detection.
    fn inks(&self) -> [Ink; 17] {
        let [light, body, shade] = self.metal;
        [
            self.cloth,
            self.deep,
            self.stitch,
            self.lining,
            self.accent,
            self.cream,
            self.muted,
            light,
            body,
            shade,
            self.stocking,
            self.tassel,
            self.bloom,
            self.hair,
            self.hair_light,
            self.hair_dark,
            self.hair_tip,
        ]
    }
}

/// Upper teeth of a drawn face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Teeth {
    #[default]
    Even,
    Fangs,
    Sharp,
}

impl Teeth {
    pub const ALL: [Self; 3] = [Self::Even, Self::Fangs, Self::Sharp];
}

/// Choices specific to the illustrated look. The default leaves every other
/// character exactly as before.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Design {
    /// Drawn eyes and a clean two-tone face instead of the sculpted ones.
    pub drawn: bool,
    /// The same drawing technique on the heads of the two adult mannequins,
    /// whatever the sliders make of them. The round face of `drawn` comes
    /// first when both are set.
    pub adult: bool,
    pub cloth: Scheme,
    pub hair: Scheme,
    pub pattern: Pattern,
    /// Blend of the tip colour along the locks, from none to full length.
    pub tips: f32,
    pub teeth: Teeth,
    /// Eyes in layers that can move over each other. On the stage the lids
    /// cut the drawing anew in every frame, a morph target cannot do that.
    #[serde(skip)]
    pub layers: bool,
}

impl Design {
    /// True for either of the drawn faces.
    #[must_use]
    pub fn is_drawn(self) -> bool {
        self.drawn || self.adult
    }

    /// Every choice as a number, for change detection.
    #[must_use]
    pub fn values(self) -> [f32; 8] {
        [
            f32::from(self.drawn),
            f32::from(self.adult),
            f32::from(self.cloth as u8),
            f32::from(self.hair as u8),
            f32::from(self.pattern as u8),
            self.tips,
            f32::from(self.teeth as u8),
            f32::from(self.layers),
        ]
    }
}

impl CausalDeformParams {
    /// Outfit cut for the painted atlas.
    pub const COUTURE: u8 = 5;
    /// Large sculpted locks for the painted atlas.
    pub const SCULPTED_HAIR: u8 = 4;

    /// Switches between the drawn face and the modelled one. A head with the
    /// illustrated proportions gets the round face, any other keeps its shape
    /// under the drawing.
    pub fn toggle_drawing(&mut self, female: bool) {
        let round = female && visage::Visage::share(self) > 0.5;
        let on = !self.design.is_drawn();
        (self.design.drawn, self.design.adult) = (on && round, on && !round);
    }

    /// True when the worn separates use the painted patterns.
    #[must_use]
    pub fn painted_cut(&self) -> bool {
        self.wardrobe.is_painted(self.outfit_style)
    }

    /// True when any visible surface samples the painted atlas.
    #[must_use]
    pub fn needs_atlas(&self) -> bool {
        self.design.is_drawn()
            || self.painted_cut()
            || self.closet().is_some()
            || self.hair_style > 0
    }

    /// A complete illustrated character. Every part remains editable.
    #[must_use]
    pub fn illustrated(scheme: Scheme) -> Self {
        let mut p = Self::camellia();
        p.outfit_style = Self::COUTURE;
        p.hair_style = Self::SCULPTED_HAIR;
        p.portrait.compact = visage::COMPACT;
        p.design = Design {
            drawn: true,
            adult: false,
            cloth: scheme,
            hair: scheme,
            pattern: match scheme {
                Scheme::Lotus => Pattern::Lotus,
                Scheme::Iris => Pattern::Cloud,
                Scheme::Peony | Scheme::Maple => Pattern::Scroll,
            },
            tips: 0.6,
            teeth: Teeth::Even,
            layers: false,
        };
        use super::atelier::Motif;
        (p.motif, p.eye_hue_deg) = match scheme {
            Scheme::Peony => (Motif::Blossom, 10.),
            Scheme::Lotus => (Motif::Diamond, 182.),
            Scheme::Iris => (Motif::Crescent, 268.),
            Scheme::Maple => (Motif::Star, 34.),
        };
        p.wardrobe.painted = true;
        p.wardrobe.hem = 0.;
        p.wardrobe.tails = 0.;
        p.wardrobe.flare = 0.;
        p
    }
}
