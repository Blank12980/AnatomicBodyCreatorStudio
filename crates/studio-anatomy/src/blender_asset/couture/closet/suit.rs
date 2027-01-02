//! The plain one-piece suit of the base outfits. It lies on the skin from the
//! root of the neck to the ankles and is dyed in one colour.
use super::super::super::underwear::{cut_cloth, Panel};
use super::super::super::{SculptedCharacterAsset, SubmeshLayer};
use super::measure::{Measure, Spot};
use super::pattern::TopCut;
use super::Top;

/// End of the sleeves along the arm, one at the elbow.
const SLEEVE: f32 = 0.62;
/// Lower edge on the pattern sheet.
const HEM: f32 = 112.0;

pub(in crate::blender_asset) fn suit(asset: &SculptedCharacterAsset) -> Option<Panel> {
    let mut all = asset.submeshes.iter();
    let body = all.find(|sm| sm.layer == SubmeshLayer::L3Body && sm.material_id == 7)?;
    let measure = Measure::take(asset, body)?;
    let neck = TopCut {
        kind: Top::Tee,
        loose: 0.0,
        hem: HEM,
        sleeve: SLEEVE,
        tucked: false,
    };
    let inside = |s: &Spot| {
        let sleeve = if s.sleeve() > 0.0 {
            (SLEEVE - s.arm.t) * 255.0
        } else {
            200.0
        };
        [neck.around_neck(s), sleeve, s.p.y - HEM]
    };
    let sheet: Vec<_> = measure.sheet(body).iter().map(inside).collect();
    let outside =
        |tri: [u32; 3]| (0..3).any(|line| tri.iter().all(|&i| sheet[i as usize][line] < 0.0));
    let cloth = cut_cloth::<2, 3>(body, outside, |p| inside(&measure.spot(p)));
    Some(cloth.hemmed(body).dyed(0.0012))
}
