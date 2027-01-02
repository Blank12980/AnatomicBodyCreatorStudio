//! Rules shared by every consumer of the breast sculpt: which characters may
//! use it, the bounds of the combined controls and the pose-dependent terms.
use super::{hair::Back, smoothstep01, CausalDeformParams, Vec3};
use std::borrow::Cow;

/// Chest size shared by all youthful looks, independent of body fat.
const NEUTRAL_SIZE: f32 = -0.28;

/// Travel of the skin over the pectoral muscle with the arm fully raised.
pub(super) const ARM_LIFT: Vec3 = Vec3::new(0.0035, 0.0130, -0.0055);

impl CausalDeformParams {
    /// Resting fullness towards the armpit on an adult model.
    pub(super) const BUST_TAIL: f32 = 0.35;

    /// Upper bounds of the seat for the youthful looks: volume, width and
    /// each of the finer controls.
    pub const SLIGHT_SEAT: [f32; 3] = [0.18, 0.05, 0.0];

    /// True when any part of the character comes from, or is styled like, the
    /// youthful looks. The parts mix freely with every base, so the test reads
    /// the parameters and never a preset name.
    #[must_use]
    pub fn youthful(&self) -> bool {
        let costume = matches!(self.outfit_style, Self::ASTRA | Self::COUTURE)
            || self.wardrobe.pieces.contains(&true);
        let p = &self.portrait;
        let styled = [
            p.compact,
            p.taper,
            p.profile,
            p.oval,
            p.round_eyes,
            p.relief,
            p.petals,
        ]
        .into_iter()
        .any(|v| v > 0.20);
        let face = self.face.eye_size > 0.35 || self.face.mouth_width < -0.50;
        let build = self.head_size > 0.12
            || self.limb_taper > 0.30
            || self.shoulder_width < -0.28
            || self.torso_length < -0.25
            || self.height_delta < -0.12;
        costume
            || self.design.drawn
            || self.hair_style == Self::SCULPTED_HAIR
            || self.wears_youthful_hair()
            || styled
            || face
            || build
    }

    /// Two tails or buns, the hair of the youthful looks in the designer.
    fn wears_youthful_hair(&self) -> bool {
        self.hair_style == Self::DESIGNED_HAIR
            && matches!(self.hair.back, Back::TwinTails | Back::Buns)
    }

    /// The parameters that geometry and motion may use.
    ///
    /// Youthful looks get a fixed chest and a slight seat without soft-tissue
    /// motion, whatever the stored values are. Adult models get the bounds that depend on size.
    /// The stored values stay, so settings survive trying a look on.
    #[must_use]
    pub fn resolved(&self, female: bool) -> Cow<'_, Self> {
        if self.youthful() {
            let mut p = self.clone();
            p.bust_size = if female {
                NEUTRAL_SIZE - p.body_fat * 0.24
            } else {
                0.0
            };
            for v in [
                &mut p.bust_fullness,
                &mut p.bust_ptosis,
                &mut p.bust_separation,
                &mut p.bust_height,
                &mut p.bust_base_width,
                &mut p.bust_lower_fullness,
                &mut p.bust_tail,
                &mut p.bust_asymmetry,
                &mut p.bust_firmness,
            ] {
                *v = 0.0;
            }
            if !female {
                // The male chest has no such ridge. Keep the neutral value, so
                // that the hash changes only together with the shape.
                p.bust_tail = Self::BUST_TAIL;
            }
            // The seat stays as slight as the looks were drawn.
            let [volume, width, finer] = Self::SLIGHT_SEAT;
            p.glute_volume = p.glute_volume.min(volume);
            p.glute_width = p.glute_width.min(width);
            for v in [
                &mut p.glute_lift,
                &mut p.glute_upper_fullness,
                &mut p.glute_fold,
                &mut p.hip_roundness,
            ] {
                *v = v.min(finer);
            }
            p.soft_offsets = Default::default();
            return Cow::Owned(p);
        }
        // A small volume has little to drape, and two large ones cannot
        // share the space over the sternum.
        let size = self.bust_side(0.0);
        let max_ptosis = 0.30 + 0.70 * smoothstep01((size + 0.35) / 1.05);
        let min_separation = -0.60 + 0.20 * size.max(0.0);
        let ptosis = self.bust_ptosis.min(max_ptosis);
        let separation = self.bust_separation.max(min_separation);
        if ptosis == self.bust_ptosis && separation == self.bust_separation {
            return Cow::Borrowed(self);
        }
        Cow::Owned(Self {
            bust_ptosis: ptosis,
            bust_separation: separation,
            ..self.clone()
        })
    }

    /// Effective size on one side: positive for left, zero for the mean.
    pub(super) fn bust_side(&self, side: f32) -> f32 {
        let sign = if side == 0.0 { 0.0 } else { side.signum() };
        let difference = 0.10 * self.bust_asymmetry.clamp(-1.0, 1.0) * sign;
        (self.bust_size + self.body_fat * 0.24 + difference).clamp(-0.95, 1.85)
    }

    /// Resting drape. Softer tissue settles lower as the volume grows.
    pub(super) fn bust_drape(&self) -> f32 {
        let load = smoothstep01((self.bust_side(0.0) + 0.30) / 1.30);
        (self.bust_ptosis - 0.22 * self.bust_firmness.clamp(-1.0, 1.0) * load).clamp(-0.4, 1.0)
    }

    /// Share of a full overhead reach on one side, from the held pose.
    pub(super) fn arm_raise(&self, side: f32) -> f32 {
        let swing = self.action.shoulder[usize::from(side < 0.0)].abs();
        smoothstep01((self.shoulder_abduction_deg - 18.0) / 77.0)
            .max(0.6 * smoothstep01((swing - 60.0) / 60.0))
    }

    /// How firmly the worn outfit holds the tissue, from none to a sports top.
    #[must_use]
    pub fn bust_support(&self) -> f32 {
        match self.outfit_style {
            1 => 0.75,
            2 => 0.10,
            Self::BLACK_UNDERWEAR => 0.45,
            _ => 0.0,
        }
    }
}

/// Displacement at the free pole. Larger volumes flatten a little more.
pub(super) fn arm_pull(side: f32, size: f32, raise: f32) -> Vec3 {
    let volume = 0.7 + 0.3 * size.clamp(0.0, 1.5);
    ARM_LIFT * Vec3::new(side, 1.0, volume) * raise
}

/// A soft ridge along the lower border of the pectoral muscle. It joins the
/// upper outer quadrant to the armpit, where the dome alone stops abruptly.
/// Distances are metres in the canonical mesh.
pub(super) fn axillary_tail(p: Vec3, anchor: Vec3, params: &CausalDeformParams) -> Vec3 {
    let amount = params.bust_tail.clamp(0.0, 1.0);
    let depth = smoothstep01((p.z - 0.004) / 0.040);
    if amount <= 0.0 || depth <= 0.0 {
        return Vec3::ZERO;
    }
    let side = if p.x < 0.0 { -1.0 } else { 1.0 };
    let size = params.bust_side(side);
    let from = [p.x * side - anchor.x - 0.044, p.y - anchor.y - 0.046];
    // Coordinates along and across the ridge.
    let along = (0.60 * from[0] + 0.80 * from[1]) / 0.044;
    let across = (0.80 * from[0] - 0.60 * from[1]) / 0.027;
    let r2 = along * along + across * across;
    if r2 > 9.0 {
        return Vec3::ZERO;
    }
    // Reach zero with zero slope at the edge of the support.
    let falloff = (-r2).exp() * smoothstep01((9.0 - r2) / 5.0);
    let height = 0.0105 * amount * (0.45 + 0.40 * (size + 0.4).clamp(0.0, 1.6));
    Vec3::new(side * 0.50, -0.12, 0.86) * (height * falloff * depth)
}

#[cfg(test)]
mod tests {
    use super::super::{atelier::Garment, couture::Scheme, deform_sculpted_character};
    use super::super::{SculptedCharacterAsset, SoftTissueFrameOffsets, Vec3};
    use super::*;
    use studio_schema::{BustPreset, MeshDetailLevel};

    fn asset() -> &'static SculptedCharacterAsset {
        super::super::couture::tests::asset("female")
    }

    /// Every control of the section at a value that would be visible.
    fn push_controls(p: &mut CausalDeformParams) {
        p.set_bust(BustPreset::Large);
        p.bust_base_width = 0.8;
        p.bust_lower_fullness = 0.9;
        p.soft_offsets.breast_l.disp_m = Vec3::new(0.0, -0.02, 0.01);
        p.soft_offsets.breast_r.disp_m = Vec3::new(0.0, -0.02, 0.01);
    }

    #[test]
    fn adult_models_are_editable_and_each_borrowed_part_locks_them() {
        for p in [
            CausalDeformParams::default(),
            CausalDeformParams::mira(),
            CausalDeformParams {
                outfit_style: 1,
                ..Default::default()
            },
        ] {
            assert!(!p.youthful());
            assert!(matches!(p.resolved(true), Cow::Borrowed(_)));
        }
        let mut looks = vec![CausalDeformParams::astra(), CausalDeformParams::camellia()];
        looks.extend(Scheme::ALL.map(CausalDeformParams::illustrated));
        for look in &looks {
            assert!(look.youthful());
        }
        // One part at a time over an adult model: face, body, hair, costume.
        type Edit = fn(&mut CausalDeformParams, &CausalDeformParams);
        let parts: [Edit; 9] = [
            |p, s| p.portrait = s.portrait,
            |p, s| p.face = s.face.clone(),
            |p, s| {
                p.head_size = s.head_size;
                p.shoulder_width = s.shoulder_width;
                p.torso_length = s.torso_length;
            },
            |p, _| p.design.drawn = true,
            |p, _| p.hair_style = CausalDeformParams::SCULPTED_HAIR,
            |p, _| {
                p.hair_style = CausalDeformParams::DESIGNED_HAIR;
                p.hair.back = Back::TwinTails;
            },
            |p, _| {
                p.hair_style = CausalDeformParams::DESIGNED_HAIR;
                p.hair.back = Back::Buns;
            },
            |p, s| p.outfit_style = s.outfit_style,
            |p, _| p.toggle_piece(Garment::Hat),
        ];
        // Everyday clothes belong to nobody. They lock no adult and free no
        // look whose face, figure or hair stays.
        for &kind in crate::blender_asset::couture::closet::Outfit::ALL {
            let mut adult = CausalDeformParams::default();
            adult.choose_closet(kind);
            assert!(!adult.youthful(), "{kind:?}");
            for look in &looks {
                let mut p = look.clone();
                p.choose_closet(kind);
                assert!(p.youthful(), "{kind:?}");
            }
        }
        for look in &looks {
            for (i, part) in parts.iter().enumerate() {
                let mut p = CausalDeformParams::mira();
                part(&mut p, look);
                assert!(p.youthful(), "part {i} left the controls open");
            }
        }
    }

    #[test]
    fn controls_and_motion_never_reach_a_youthful_mesh() {
        let asset = asset();
        for look in [
            CausalDeformParams::astra(),
            CausalDeformParams::illustrated(Scheme::Peony),
        ] {
            let mut pushed = look.clone();
            push_controls(&mut pushed);
            pushed.body_fat = look.body_fat;
            let a = deform_sculpted_character(asset, &look, MeshDetailLevel::Draft);
            let b = deform_sculpted_character(asset, &pushed, MeshDetailLevel::Draft);
            assert_eq!(a.causal_hashes.l2, b.causal_hashes.l2);
            for (x, y) in a.submeshes.iter().zip(&b.submeshes) {
                assert!(x
                    .vertices
                    .iter()
                    .zip(&y.vertices)
                    .all(|(v, w)| v.pos == w.pos));
            }
            let resolved = pushed.resolved(true);
            assert_eq!(resolved.soft_offsets, SoftTissueFrameOffsets::default());
            assert!((resolved.bust_size + 0.24 * resolved.body_fat - NEUTRAL_SIZE).abs() < 1e-6);
        }
    }

    #[test]
    fn a_male_chest_fills_and_rises_without_a_volume_of_its_own() {
        let asset = super::super::couture::tests::asset("male");
        let skin = |edit: fn(&mut CausalDeformParams)| {
            let mut p = CausalDeformParams::default();
            edit(&mut p);
            let ch = deform_sculpted_character(asset, &p, MeshDetailLevel::Draft);
            let mut all = ch.submeshes.into_iter();
            all.find(|s| s.material_id == 7).unwrap().vertices
        };
        let plain = skin(|_| {});
        let change = |edit: fn(&mut CausalDeformParams)| {
            let pairs = plain.iter().map(|v| v.pos).zip(skin(edit));
            let moved: Vec<_> = pairs.map(|(p, v)| (p, v.pos - p)).collect();
            // Neck, belly and back stay as they are.
            for (p, by) in &moved {
                let chest = p.z > 0.0 && (1.10..1.50).contains(&p.y);
                assert!(chest || by.length() < 0.002, "{p} moves by {by}");
            }
            moved.into_iter().map(|(_, by)| by)
        };
        let full = change(|p| p.bust_fullness = 1.0);
        assert!((0.006..0.020).contains(&full.map(|by| by.z).fold(0.0, f32::max)));
        let high = change(|p| p.bust_height = 0.5);
        assert!((0.008..0.020).contains(&high.map(|by| by.y).fold(0.0, f32::max)));
        let low = change(|p| p.bust_height = -0.5);
        assert!((-0.020..-0.008).contains(&low.map(|by| by.y).fold(0.0, f32::min)));
    }

    /// Skin vertices of the chest that lie outside the garment covering them.
    fn uncovered(asset: &SculptedCharacterAsset, p: &CausalDeformParams) -> (usize, usize) {
        let model = deform_sculpted_character(asset, p, MeshDetailLevel::Ultra);
        let skin = model.submeshes.iter().find(|s| s.material_id == 7).unwrap();
        let cloth = model
            .submeshes
            .iter()
            .find(|s| s.material_id == 19)
            .unwrap();
        // Subdivided vertices have no bind position. Select them on the same
        // skin without a pose, where the chest is a simple box.
        let still = CausalDeformParams {
            torso_lean_deg: 0.0,
            shoulder_abduction_deg: 0.0,
            ..p.clone()
        };
        let still = deform_sculpted_character(asset, &still, MeshDetailLevel::Ultra);
        let bind: Vec<bool> = (still.submeshes.iter())
            .find(|s| s.material_id == 7)
            .unwrap()
            .vertices
            .iter()
            .map(|v| v.pos)
            .map(|p| p.z > 0.0 && p.x.abs() < 0.13 && (1.10..1.34).contains(&p.y))
            .collect();
        let cell = |v: Vec3| {
            let c = (v / 0.02).floor();
            [c.x as i32, c.y as i32, c.z as i32]
        };
        let mut grid = std::collections::HashMap::<_, Vec<[Vec3; 3]>>::new();
        for t in cloth.indices.chunks_exact(3) {
            let tri = [t[0], t[1], t[2]].map(|i| cloth.vertices[i as usize].pos);
            let low = cell(tri[0].min(tri[1]).min(tri[2]) - Vec3::splat(0.006));
            let high = cell(tri[0].max(tri[1]).max(tri[2]) + Vec3::splat(0.006));
            for x in low[0]..=high[0] {
                for y in low[1]..=high[1] {
                    for z in low[2]..=high[2] {
                        grid.entry([x, y, z]).or_default().push(tri);
                    }
                }
            }
        }
        // Distance along the outward normal to the cloth, negative inside.
        let hit = |o: Vec3, n: Vec3, [a, b, c]: [Vec3; 3]| {
            let (e, f) = (b - a, c - a);
            let q = n.cross(f);
            let det = e.dot(q);
            if det.abs() < 1e-14 {
                return None;
            }
            let u = (o - a).dot(q) / det;
            let r = (o - a).cross(e);
            let v = n.dot(r) / det;
            (u >= 0.0 && v >= 0.0 && u + v <= 1.0).then(|| f.dot(r) / det)
        };
        let (mut covered, mut outside) = (0, 0);
        for (v, rest) in skin.vertices.iter().zip(&bind) {
            // The sculpt acts on the front of the chest only.
            if !rest {
                continue;
            }
            let Some(near) = grid.get(&cell(v.pos)) else {
                continue;
            };
            let gap = near
                .iter()
                .filter_map(|&t| hit(v.pos, v.normal, t))
                .filter(|d| d.abs() < 0.006)
                .min_by(|a, b| a.abs().total_cmp(&b.abs()));
            covered += usize::from(gap.is_some());
            outside += usize::from(gap.is_some_and(|d| d < 0.0));
        }
        (covered, outside)
    }

    #[test]
    fn skin_stays_under_the_top_in_every_shape_and_pose() {
        let asset = asset();
        type Pose = fn(&mut CausalDeformParams);
        let poses: [Pose; 4] = [
            |_| {},
            |p| p.torso_lean_deg = 45.0,
            |p| p.shoulder_abduction_deg = 90.0,
            |p| {
                p.bust_asymmetry = 1.0;
                p.bust_firmness = -1.0;
                p.bust_tail = 1.0;
            },
        ];
        let failures: Vec<String> = std::thread::scope(|scope| {
            let mut jobs = Vec::new();
            let outfits = [1, CausalDeformParams::BLACK_UNDERWEAR];
            let sizes = [-0.9, 0.0, 0.6, 1.29];
            let cases = outfits.into_iter().flat_map(|o| sizes.map(|s| (o, s)));
            for (outfit_style, bust_size) in cases {
                for (i, pose) in poses.into_iter().enumerate() {
                    let asset = &asset;
                    jobs.push(scope.spawn(move || {
                        let mut p = CausalDeformParams {
                            outfit_style,
                            bust_size,
                            bust_ptosis: 0.26 * bust_size.max(0.0),
                            hair_style: 0,
                            ..Default::default()
                        };
                        pose(&mut p);
                        let (covered, outside) = uncovered(asset, &p);
                        assert!(covered > 1000, "{covered}");
                        (outside * 1000 > covered)
                            .then(|| format!("outfit {outfit_style} size {bust_size} pose {i}: {outside} of {covered}"))
                    }));
                }
            }
            jobs.into_iter().filter_map(|j| j.join().unwrap()).collect()
        });
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn combined_limits_depend_on_size_and_keep_stored_values() {
        let mut p = CausalDeformParams {
            bust_size: -0.9,
            bust_ptosis: 1.0,
            bust_separation: -0.6,
            ..Default::default()
        };
        let small = p.resolved(true).bust_ptosis;
        assert!((small - 0.30).abs() < 1e-6);
        assert_eq!(p.resolved(true).bust_separation, -0.6);
        p.bust_size = 1.5;
        let large = p.resolved(true);
        assert_eq!(large.bust_ptosis, 1.0);
        assert!((large.bust_separation + 0.30).abs() < 1e-6);
        assert_eq!((p.bust_ptosis, p.bust_separation), (1.0, -0.6));
        // Resolving twice changes nothing: motion and mesh may both do it.
        assert_eq!(large.resolved(true).as_ref(), large.as_ref());
    }

    #[test]
    fn asymmetry_and_raised_arms_act_on_the_expected_side() {
        let asset = asset();
        let front = |p: &CausalDeformParams| {
            let model = deform_sculpted_character(asset, p, MeshDetailLevel::Standard);
            let skin = model.submeshes.iter().find(|s| s.material_id == 7).unwrap();
            [1.0, -1.0].map(|side| {
                skin.vertices
                    .iter()
                    .filter(|v| v.pos.x * side > 0.04 && v.pos.x * side < 0.13)
                    .filter(|v| (1.11..1.32).contains(&v.pos.y))
                    .map(|v| v.pos)
                    .max_by(|a, b| a.z.total_cmp(&b.z))
                    .unwrap()
            })
        };
        let mut p = CausalDeformParams {
            bust_size: 0.6,
            ..Default::default()
        };
        let [l, r] = front(&p);
        assert!((l.z - r.z).abs() < 0.0015, "{l} {r}");
        p.bust_asymmetry = 1.0;
        let [wide, narrow] = front(&p);
        assert!(wide.z > l.z + 0.002 && narrow.z < r.z - 0.002);
        p.bust_asymmetry = 0.0;
        p.shoulder_abduction_deg = 95.0;
        let raised = front(&p);
        for (a, b) in raised.iter().zip([l, r]) {
            assert!(a.y > b.y + 0.004 && a.z < b.z - 0.002, "{b} -> {a}");
        }
    }
}
