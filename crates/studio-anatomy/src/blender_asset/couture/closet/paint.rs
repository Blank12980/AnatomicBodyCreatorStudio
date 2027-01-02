//! Paint for the catalogue. Its patches lie where the costume has its own, as
//! only one of the two is worn at a time.
use super::super::canvas::{hex, mix, rect, shown, tone, Canvas, Ink};
use super::super::paint::UNITS;
use super::{Closet, Dye, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Patch {
    TopBody,
    TopSleeve,
    Rib,
    Hood,
    Pocket,
    Sock,
    LegFront,
    LegBack,
    Skirt,
    Shoe,
    Sole,
    HatSide,
    HatTop,
    Waist,
    Flat,
}

impl Patch {
    /// `[x, y, width, height]` in atlas units.
    pub const fn area(self) -> [u32; 4] {
        match self {
            Self::TopBody => [0, 0, 1024, 1024],
            Self::TopSleeve => [0, 1024, 512, 768],
            Self::Rib => [512, 1024, 512, 96],
            Self::Hood => [512, 1120, 512, 256],
            Self::Pocket => [512, 1376, 256, 192],
            Self::Sock => [768, 1376, 256, 256],
            Self::LegFront => [1024, 0, 512, 1280],
            Self::LegBack => [1536, 0, 512, 1280],
            Self::Skirt => [1024, 0, 1024, 1280],
            Self::Shoe => [0, 1792, 512, 256],
            Self::Sole => [768, 1856, 256, 96],
            Self::HatSide => [512, 1632, 512, 160],
            Self::HatTop => [512, 1792, 160, 256],
            Self::Waist => [512, 1568, 256, 64],
            Self::Flat => [768, 1792, 256, 64],
        }
    }

    pub fn uv(self, u: f32, v: f32) -> Vec2 {
        let [x, y, w, h] = self.area().map(|v| v as f32);
        let inset = 3.0;
        Vec2::new(
            x + inset + u.clamp(0.0, 1.0) * (w - 2.0 * inset),
            y + inset + v.clamp(0.0, 1.0) * (h - 2.0 * inset),
        ) / UNITS as f32
    }

    /// Patches a choice of clothes needs.
    pub fn worn(closet: &Closet) -> Vec<Self> {
        let mut out = vec![
            Self::TopBody,
            Self::TopSleeve,
            Self::Rib,
            Self::Hood,
            Self::Pocket,
            Self::Sock,
            Self::Shoe,
            Self::Sole,
            Self::HatSide,
            Self::HatTop,
            Self::Waist,
            Self::Flat,
        ];
        if closet.bottom.is_skirt() {
            out.push(Self::Skirt);
        } else {
            out.extend([Self::LegFront, Self::LegBack]);
        }
        out
    }
}

/// Flat colours for small parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(in super::super) enum Hue {
    Top,
    Trim,
    Bottom,
    Shoes,
    Hat,
    Base,
    Sock,
    Rubber,
    Leather,
    Dark,
    Pearl,
    Gold,
    Silver,
    Glass,
    BottomDark,
    TopDark,
}

impl Hue {
    const ALL: [Self; 16] = [
        Self::Top,
        Self::Trim,
        Self::Bottom,
        Self::Shoes,
        Self::Hat,
        Self::Base,
        Self::Sock,
        Self::Rubber,
        Self::Leather,
        Self::Dark,
        Self::Pearl,
        Self::Gold,
        Self::Silver,
        Self::Glass,
        Self::BottomDark,
        Self::TopDark,
    ];

    pub fn uv(self) -> Vec2 {
        let i = self as u32;
        let [x, y, ..] = Patch::Flat.area();
        Vec2::new(
            (x + 16 + 32 * (i % 8)) as f32,
            (y + 16 + 32 * (i / 8)) as f32,
        ) / UNITS as f32
    }
}

impl From<Hue> for Vec2 {
    fn from(hue: Hue) -> Self {
        hue.uv()
    }
}

/// The painter of the catalogue.
pub(in super::super) struct Wardrobe<'a>(pub &'a Closet);

impl Wardrobe<'_> {
    pub(in super::super) fn ink(&self, of: Dye) -> Ink {
        shown(self.0.dye(of))
    }

    pub fn base(&self, patch: Patch) -> Ink {
        match patch {
            Patch::TopBody | Patch::TopSleeve | Patch::Hood | Patch::Pocket => self.ink(Dye::Top),
            Patch::Rib => self.ink(Dye::Trim),
            Patch::LegFront | Patch::LegBack | Patch::Skirt | Patch::Waist => self.ink(Dye::Bottom),
            Patch::Shoe => self.ink(Dye::Shoes),
            Patch::HatSide | Patch::HatTop => self.ink(Dye::Hat),
            Patch::Sock => self.hue(Hue::Sock),
            Patch::Sole => self.hue(Hue::Rubber),
            Patch::Flat => self.ink(Dye::Base),
        }
    }

    pub(in super::super) fn hue(&self, hue: Hue) -> Ink {
        match hue {
            Hue::Top => self.ink(Dye::Top),
            Hue::Trim => self.ink(Dye::Trim),
            Hue::Bottom => self.ink(Dye::Bottom),
            Hue::Shoes => self.ink(Dye::Shoes),
            Hue::Hat => self.ink(Dye::Hat),
            Hue::Base => self.ink(Dye::Base),
            Hue::Sock => mix(self.ink(Dye::Trim), hex(0xffffff), 0.55),
            Hue::Rubber => hex(0xf2efe9),
            Hue::Leather => hex(0x5a3a2a),
            Hue::Dark => hex(0x1f1d24),
            Hue::Pearl => hex(0xf3ece2),
            Hue::Gold => hex(0xd9b062),
            Hue::Silver => hex(0xc9ced8),
            Hue::Glass => hex(0x22303c),
            Hue::BottomDark => tone(self.ink(Dye::Bottom), -0.35),
            Hue::TopDark => tone(self.ink(Dye::Top), -0.35),
        }
    }

    pub(super) fn swatches(&self, c: &mut Canvas) {
        for hue in Hue::ALL {
            let i = hue as u32;
            let low = Vec2::new((32 * (i % 8)) as f32, (32 * (i / 8)) as f32);
            let high = low + Vec2::splat(32.0);
            let ink = self.hue(hue);
            if matches!(hue, Hue::Gold | Hue::Silver) {
                c.gild(&rect(low, high), |_| ink);
            } else {
                c.rect(low, high, ink);
            }
        }
    }
}
