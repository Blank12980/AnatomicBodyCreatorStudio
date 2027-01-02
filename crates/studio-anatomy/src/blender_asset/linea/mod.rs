//! LINEA source meshes and the opt-in adult ATLAS surface.
mod fit;
mod pack;
#[cfg(test)]
mod tests;
use super::{fnv1a_f32, CausalDeformParams, Vec3};
pub(super) use fit::dress;
pub(super) use pack::Library;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Slot {
    Top,
    Shorts,
    Boots,
    Socks,
    Tights,
    Underwear,
}

impl Slot {
    pub const ALL: [Self; 6] = [
        Self::Top,
        Self::Shorts,
        Self::Boots,
        Self::Socks,
        Self::Tights,
        Self::Underwear,
    ];
    #[must_use]
    pub const fn items(self) -> &'static [u8] {
        match self {
            Self::Top => &[
                0, 1, 2, 3, 4, 5, 6, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30,
            ],
            Self::Shorts => &[0, 7, 8, 9],
            Self::Boots => &[0, 10, 11, 12],
            Self::Socks => &[0, 13, 14, 15],
            Self::Tights => &[0, 31, 32, 33],
            Self::Underwear => &[0, 34, 35, 36, 37, 38],
        }
    }
}
pub const NAMES: [&str; 39] = [
    "", "Petal", "Rally", "Vector", "Cloud", "Switch", "Summit", "Court", "Marina", "Cargo",
    "Quarry", "Metro", "Alpine", "Tabi", "Track", "Alpin", "Aran", "Meringue", "Forester",
    "Varsity", "Blossom", "Polar", "Box", "Drift", "Square", "Loft", "Pilot", "Fjord", "Dune",
    "Night", "Fog", "Sable", "Garnet", "Argyle", "Alba", "Sprint", "Iris", "Noir", "Neige",
];

/// RGBA swatch sampled at the garment's original pattern coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Print {
    pixels: Arc<[[u8; 4]]>,
    hash: u32,
}
impl Print {
    pub const SIDE: usize = 256;
    #[must_use]
    pub fn from_rgba(pixels: Vec<[u8; 4]>) -> Option<Self> {
        if pixels.len() != Self::SIDE * Self::SIDE {
            return None;
        }
        let hash = pixels.iter().flatten().fold(2166136261u32, |h, &v| {
            (h ^ u32::from(v)).wrapping_mul(16777619)
        });
        Some(Self {
            pixels: pixels.into(),
            hash,
        })
    }

    #[must_use]
    pub fn as_rgba(&self) -> &[[u8; 4]] {
        &self.pixels
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub(super) worn: [u8; 6],
    pub tint: [Option<[f32; 3]>; 6],
    pub pull: f32,
    pub(super) separate_top: Option<u8>,
}
impl Look {
    #[must_use]
    pub fn item(self, slot: Slot) -> u8 {
        self.worn[slot as usize]
    }

    #[must_use]
    pub const fn worn(&self) -> [u8; 6] {
        self.worn
    }

    #[must_use]
    pub const fn separate_top(&self) -> Option<u8> {
        self.separate_top
    }

    pub fn from_validated(
        worn: [u8; 6],
        tint: [Option<[f32; 3]>; 6],
        pull: f32,
        separate_top: Option<u8>,
    ) -> Result<Self, String> {
        for (slot, &item) in Slot::ALL.into_iter().zip(&worn) {
            if !slot.items().contains(&item) {
                return Err(format!("invalid LINEA item {item} for slot {slot:?}"));
            }
        }
        for (slot, color) in Slot::ALL.into_iter().zip(&tint) {
            if let Some(rgb) = color {
                if rgb
                    .iter()
                    .any(|c| !c.is_finite() || !(0.0..=1.0).contains(c))
                {
                    return Err(format!(
                        "invalid LINEA tint color for slot {slot:?}: expected finite 0..=1 RGB"
                    ));
                }
            }
        }
        if !pull.is_finite() || !(0.0..=1.0).contains(&pull) {
            return Err("invalid LINEA pull: expected finite 0..=1".to_owned());
        }
        if let Some(top) = separate_top {
            if worn[Slot::Underwear as usize] == 0 {
                return Err("invalid LINEA separate_top: underwear bottom is not worn".to_owned());
            }
            if top == 0 || !Slot::Underwear.items().contains(&top) {
                return Err(format!("invalid LINEA separate_top item {top}"));
            }
        }
        let mut look = Self {
            worn,
            tint,
            pull,
            separate_top,
        };
        if !look.can_pull() {
            look.pull = 0.0;
        }
        Ok(look)
    }
    pub fn set(&mut self, slot: Slot, number: u8) {
        if slot.items().contains(&number) {
            self.worn[slot as usize] = number;
            if slot == Slot::Underwear {
                self.separate_top = None;
            }
            if slot == Slot::Top {
                self.pull = 0.;
            }
            self.tint[slot as usize] = None;
        }
    }
    #[must_use]
    pub fn underwear_top(self) -> u8 {
        self.separate_top.unwrap_or(self.item(Slot::Underwear))
    }
    pub fn cycle_underwear_top(&mut self, next: bool) {
        if self.item(Slot::Underwear) != 0 {
            let start = self.underwear_top();
            self.separate_top = Some(34 + (start - 34 + if next { 1 } else { 4 }) % 5);
        }
    }
    pub fn cycle(&mut self, slot: Slot, next: bool) {
        let items = slot.items();
        let i = items
            .iter()
            .position(|&v| v == self.item(slot))
            .unwrap_or(0);
        self.set(
            slot,
            items[if next {
                (i + 1) % items.len()
            } else {
                (i + items.len() - 1) % items.len()
            }],
        );
    }
    #[must_use]
    pub fn can_pull(self) -> bool {
        matches!(self.item(Slot::Top),1..=3|22..=24)
    }
    #[must_use]
    pub fn casual() -> Self {
        Self {
            worn: [22, 9, 11, 14, 0, 0],
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dynamics {
    pub enabled: bool,
    pub influence: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub gravity: f32,
}
impl Default for Dynamics {
    fn default() -> Self {
        Self {
            enabled: false,
            influence: 1.,
            stiffness: 1.,
            damping: 1.,
            gravity: 1.,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fitting {
    pub look: Look,
    pub prints: [Option<Print>; 6],
    pub anatomy: Dynamics,
    /// Metres, in the rotating pelvis frame. Four independent V4 zones.
    pub offsets: [Vec3; 4],
    pub cloth: Vec3,
}

impl CausalDeformParams {
    pub const LINEA: u8 = 7;
    #[must_use]
    pub fn atlas_visible(&self) -> bool {
        self.linea.anatomy.enabled
            && (self.outfit_style == 0
                || (self.outfit_style == Self::LINEA
                    && [Slot::Shorts, Slot::Tights, Slot::Underwear]
                        .into_iter()
                        .all(|s| self.linea.look.item(s) == 0)))
    }
    #[must_use]
    pub fn pull(&self) -> f32 {
        if self.outfit_style == Self::LINEA && self.linea.look.can_pull() {
            self.linea.look.pull.clamp(0., 1.)
        } else {
            0.
        }
    }
    pub(super) fn linea_hash(&self, mut h: u32) -> u32 {
        if self.outfit_style == Self::LINEA {
            for (i, &j) in self.linea.look.worn.iter().enumerate() {
                h = fnv1a_f32(h, j.into());
                for c in self.linea.look.tint[i].unwrap_or([-1.; 3]) {
                    h = fnv1a_f32(h, c);
                }
                if let Some(p) = &self.linea.prints[i] {
                    h ^= p.hash;
                }
            }
            h = fnv1a_f32(h, self.linea.look.underwear_top().into());
            h = fnv1a_f32(h, self.pull());
            for c in self.linea.cloth.to_array() {
                h = fnv1a_f32(h, c);
            }
        }
        if self.atlas_visible() {
            h = fnv1a_f32(h, 4.);
            for v in self.linea.offsets {
                for x in v.to_array() {
                    h = fnv1a_f32(h, x);
                }
            }
        }
        h
    }
}
