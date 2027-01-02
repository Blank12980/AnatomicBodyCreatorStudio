//! Hair as chains that hang in the world. The scalp carries the roots, gravity
//! and the cut give every node a place of rest, and each lock keeps its own
//! momentum on the way there. Locks slide over the head, the clothes and the
//! arms, they lie on each other the way they were cut, and never stretch.
use crate::SoftTissuePhysicsConfig;
use studio_anatomy::blender_asset::hair::{Coiffure, Guide, HairChain, Scene, Zone, NODES};
use studio_math::Vec3;

const DT: f32 = 1.0 / 240.0;
/// A root that moves further than this in one step was placed anew.
const JUMP: f32 = 0.12;

/// What one lock remembers besides its place.
struct Strand {
    speed: HairChain,
    /// Pull towards the place of rest, radians per second.
    rate: [f32; NODES],
    /// Displacements in the bind pose.
    offset: HairChain,
}

impl Strand {
    fn new(guide: &Guide, scene: &Scene) -> Self {
        // A free lock swings like a pendulum of its length, a short one like a
        // blade of grass. Close to the root it is held by its neighbours and
        // the scalp.
        let stiff = match guide.zone {
            Zone::Fringe => 1.9,
            Zone::Temple | Zone::Back => 1.35,
            Zone::Tail => 1.15,
            Zone::Crest => 3.4,
        };
        let long = guide.length() * scene.head.scale.y;
        let hanging = stiff * (9.81 / (long + 0.02)).sqrt();
        let free = hanging.hypot(0.08 / (long * long)).min(40.0);
        let rate = std::array::from_fn(|i| {
            let t = i as f32 / (NODES - 1) as f32;
            free + (46.0 - free).max(0.0) * (1.0 - t).powi(3)
        });
        Self {
            speed: [Vec3::ZERO; NODES],
            rate,
            offset: [Vec3::ZERO; NODES],
        }
    }

    /// Moves every node by its own momentum, without regard to the others.
    /// `rest` is the last place of rest and `goal` the new one. Returns the
    /// places the speed of this step is counted from.
    fn fly(
        &mut self,
        at: &mut HairChain,
        [rest, goal]: [&HairChain; 2],
        zone: Zone,
        cfg: &SoftTissuePhysicsConfig,
        wind: Vec3,
    ) -> HairChain {
        // Without any jiggle the hair moves with the head.
        let jiggle = cfg.jiggle_scale.clamp(0.0, 2.0);
        let carried = 1.0 - jiggle.min(1.0) - 0.5 * (jiggle - 1.0).max(0.0);
        let mut from = *at;
        let stiffness = cfg.stiffness.clamp(0.2, 2.0).sqrt();
        let share = if zone == Zone::Crest { 0.16 } else { 0.40 };
        let heavier = 9.81 * (cfg.gravity_scale.clamp(0.0, 2.0) - 1.0);
        let mut way = 0.0;
        for i in 1..NODES {
            way += goal[i].distance(goal[i - 1]);
            let t = i as f32 / (NODES - 1) as f32;
            let shift = goal[i] - rest[i];
            from[i] += shift * carried;
            at[i] = from[i];
            let rate = self.rate[i] * stiffness;
            let grip = 2.0 * share * cfg.damping.clamp(0.15, 1.5) * rate;
            let relative = (wind - self.speed[i]).clamp_length_max(8.0);
            let air = t * (0.5 + 0.55 * relative.length());
            // Hair gives way easily and does not turn over: the further a lock
            // is thrown for its length, the harder it pulls back.
            let off = goal[i] - at[i];
            let thrown = (off.length_squared() / (way * way)).min(4.0);
            let force = off * (rate * rate * (1.0 + 5.0 * thrown * thrown))
                + shift / DT * (grip * (1.0 - carried))
                + wind * air
                + Vec3::NEG_Y * (heavier * t * 0.5);
            self.speed[i] = (self.speed[i] + force * DT) / (1.0 + (grip + air) * DT);
            at[i] += self.speed[i] * DT;
        }
        at[0] = goal[0];
        self.speed[0] = Vec3::ZERO;
        from
    }
}

/// Hair is springy: a lock may lean and wave but not curl up. Three nodes in a
/// row draw each other back into the bend they have at rest.
fn unbend(at: &mut HairChain, rest: &HairChain) {
    const PULL: f32 = 0.10;
    for i in 1..NODES - 1 {
        let off = |k: usize| at[k] - rest[k];
        let shift = (0.5 * (off(i - 1) + off(i + 1)) - off(i)) * PULL;
        at[i] += 0.5 * shift;
        at[i + 1] -= 0.25 * shift;
        if i > 1 {
            at[i - 1] -= 0.25 * shift;
        }
    }
}

#[derive(Default)]
pub struct HairSolver {
    worn: Option<Coiffure>,
    strands: Vec<Strand>,
    /// Where the locks are, and where they would rest in the last pose.
    at: Vec<HairChain>,
    rest: Vec<HairChain>,
    kick: bool,
}

impl HairSolver {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// A push for the next step, to try out the settings.
    pub fn impulse(&mut self) {
        self.kick = true;
    }

    /// Takes over a new cut or a new head. Hair in motion keeps moving when
    /// only its shape was edited.
    fn wear(&mut self, locks: &Coiffure, goals: &[HairChain], scene: &Scene) {
        let mut strands: Vec<_> = locks
            .guides()
            .iter()
            .map(|g| Strand::new(g, scene))
            .collect();
        let mut at = goals.to_vec();
        if strands.len() == self.strands.len() {
            for (new, old) in strands.iter_mut().zip(&self.strands) {
                new.speed = old.speed;
            }
            for (at, (now, rest)) in at.iter_mut().zip(self.at.iter().zip(&self.rest)) {
                for (p, (now, rest)) in at.iter_mut().zip(now.iter().zip(rest)).skip(1) {
                    *p += *now - *rest;
                }
            }
        }
        (self.strands, self.at, self.rest) = (strands, at, goals.to_vec());
        self.worn = Some(locks.clone());
    }

    /// One step of 1/240 second towards a pose. `speed` is the way the figure
    /// covers in metres per second while it stays in the picture.
    pub fn step(
        &mut self,
        locks: &Coiffure,
        scene: &Scene,
        cfg: &SoftTissuePhysicsConfig,
        speed: f32,
    ) {
        if !cfg.enabled {
            self.clear();
            return;
        }
        let guides = locks.guides();
        let (goals, lie) = scene.rest();
        if !self.worn.as_ref().is_some_and(|w| w.is_same(locks)) {
            self.wear(locks, &goals, scene);
        }
        for (i, goal) in goals.iter().enumerate() {
            if self.rest[i][0].distance(goal[0]) > JUMP {
                (self.at[i], self.rest[i]) = (*goal, *goal);
                self.strands[i].speed = [Vec3::ZERO; NODES];
            }
        }
        if std::mem::take(&mut self.kick) {
            let push = Vec3::new(0.9, 0.6, -1.3) * cfg.jiggle_scale.clamp(0.0, 2.0);
            for s in &mut self.strands {
                for i in 1..NODES {
                    s.speed[i] += push * (i as f32 / (NODES - 1) as f32);
                }
            }
        }
        let wind = Vec3::NEG_Z * speed;
        let all = self.strands.iter_mut().zip(&mut self.at).enumerate();
        let before: Vec<_> = all
            .map(|(i, (s, at))| s.fly(at, [&self.rest[i], &goals[i]], guides[i].zone, cfg, wind))
            .collect();
        self.rest = goals;

        let scale = scene.head.scale;
        let order = scene.order();
        let lie = order.turned(&lie, &self.rest, &self.at, scene.head.position);
        // The way from each node to the one before.
        let ways = guides.iter().map(|g| -> [f32; NODES] {
            let way = |k: usize| ((g.rest[k] - g.rest[k.max(1) - 1]) * scale).length();
            std::array::from_fn(way)
        });
        let ways: Vec<_> = ways.collect();
        for _ in 0..3 {
            order.part(&mut self.at, &lie, scale.y);
            for ((at, rest), ways) in self.at.iter_mut().zip(&self.rest).zip(&ways) {
                unbend(at, rest);
                for (k, way) in ways.iter().enumerate().skip(1) {
                    let delta = at[k] - at[k - 1];
                    let error = delta - delta.normalize_or(Vec3::NEG_Y) * *way;
                    let share = if k == 1 { 0.0 } else { 0.5 };
                    at[k - 1] += error * share;
                    at[k] -= error * (1.0 - share);
                }
            }
        }
        for (i, (g, before)) in guides.iter().zip(&before).enumerate() {
            // The locks below have found their place.
            let (below, rest) = self.at.split_at_mut(i);
            let (at, s) = (&mut rest[0], &mut self.strands[i]);
            for (k, before) in before.iter().enumerate().skip(1) {
                let free = at[k];
                let to = order.on_top((i, k), at, below, &lie, scale.y);
                let (place, touched) = scene.follow(g, k, at[k - 1], to, ways[i][k]);
                let mut speed = (free - *before) / DT;
                if touched || to != free {
                    // What is in the way stops the lock but does not throw it.
                    let out = (place - free).normalize_or_zero();
                    speed -= out * speed.dot(out).min(0.0);
                    speed *= 0.985;
                } else {
                    speed += (place - free) / DT;
                }
                (at[k], s.speed[k]) = (place, speed.clamp_length_max(6.0));
            }
            s.offset = std::array::from_fn(|k| scene.head.local(at[k]) - g.rest[k]);
            s.offset[0] = Vec3::ZERO;
        }
    }

    /// Writes the displacements of the last step. False when nothing visible
    /// has changed.
    pub fn sample(&self, out: &mut Vec<HairChain>) -> bool {
        let mut changed = out.len() != self.strands.len();
        out.resize(self.strands.len(), [Vec3::ZERO; NODES]);
        for (s, dst) in self.strands.iter().zip(out.iter_mut()) {
            changed |= s
                .offset
                .iter()
                .zip(dst.iter())
                .any(|(v, last)| v.distance_squared(*last) > 0.00004_f32.powi(2));
            *dst = s.offset;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use studio_anatomy::blender_asset::hair::{Back, Bangs, HairDesign, Sides};
    use studio_anatomy::{CausalDeformParams, SculptedCharacterAsset};

    fn asset(name: &str) -> SculptedCharacterAsset {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/characters")
            .join(name);
        SculptedCharacterAsset::load_from_path(&path).unwrap()
    }

    fn long() -> CausalDeformParams {
        CausalDeformParams {
            hair_style: CausalDeformParams::DESIGNED_HAIR,
            hair: HairDesign {
                bangs: Bangs::Pointed,
                sides: Sides::Locks,
                back: Back::Long,
                length: 0.5,
                temples: 0.6,
                ..HairDesign::default()
            },
            ..Default::default()
        }
    }

    /// Runs one step for a pose and returns the tips in the world.
    fn tick(
        solver: &mut HairSolver,
        asset: &SculptedCharacterAsset,
        p: &CausalDeformParams,
        locks: &Coiffure,
        cfg: &SoftTissuePhysicsConfig,
        speed: f32,
    ) -> Vec<Vec3> {
        let scene = locks.scene(asset, p);
        solver.step(locks, &scene, cfg, speed);
        solver.at.iter().map(|at| at[NODES - 1]).collect()
    }

    /// Middle of the ends of the loose back hair.
    fn mean(locks: &Coiffure, tips: &[Vec3]) -> Vec3 {
        let all = locks.guides().iter().zip(tips);
        let back: Vec<_> = all.filter(|(g, _)| g.zone == Zone::Back).collect();
        back.iter().map(|(_, p)| **p).sum::<Vec3>() / back.len() as f32
    }

    /// Loose hair of one kind.
    fn loose(back: Back) -> CausalDeformParams {
        let mut p = long();
        p.hair.back = back;
        p
    }

    #[test]
    fn locks_keep_their_length_and_their_place_through_a_turn_and_back() {
        let cfg = SoftTissuePhysicsConfig::default();
        for name in ["female_canon.abcs", "male_canon.abcs"] {
            let asset = asset(name);
            let mut p = long();
            let locks = asset.coiffure(&p).unwrap();
            let guides = locks.guides();
            // Locks of one layer that lie side by side.
            let mut pairs = Vec::new();
            for (i, a) in guides.iter().enumerate() {
                for (j, b) in guides.iter().enumerate().skip(i + 1) {
                    let beside = (a.zone, a.layer) == (b.zone, b.layer) && a.zone == Zone::Back;
                    for k in 2..NODES {
                        let away = a.rest[k].distance(b.rest[k]);
                        if beside && away < a.width[k] + b.width[k] {
                            pairs.push((i, j, k, away));
                        }
                    }
                }
            }
            assert!(pairs.len() > 30, "{name}: {} pairs", pairs.len());
            let mut solver = HairSolver::default();
            let mut nearest = f32::MAX;
            for tick_no in 0..780 {
                let at = |from: f32, len: f32| ((tick_no as f32 - from) / len).clamp(0.0, 1.0);
                p.head_yaw_deg = 32.0 * at(200.0, 68.0) - 55.0 * at(320.0, 94.0);
                if tick_no == 150 {
                    solver.impulse();
                }
                tick(&mut solver, &asset, &p, &locks, &cfg, 0.0);
                for (at, g) in solver.at.iter().zip(guides) {
                    for (now, rest) in at.windows(2).zip(g.rest.windows(2)) {
                        let ratio = now[0].distance(now[1]) / rest[0].distance(rest[1]);
                        assert!((ratio - 1.0).abs() < 0.001, "{name}: stretched {ratio}");
                    }
                }
                for &(i, j, k, away) in &pairs {
                    let [a, b] = [i, j].map(|i| solver.at[i][k]);
                    nearest = nearest.min(a.distance(b) / away);
                }
            }
            assert!(nearest > 0.5, "{name}: {nearest} of the way at rest");
        }
    }

    #[test]
    fn upper_locks_stay_on_the_lower_ones_through_a_run() {
        let cfg = SoftTissuePhysicsConfig::default();
        let asset = asset("female_canon.abcs");
        for back in [Back::Crop, Back::Bob, Back::Layers, Back::Long] {
            let mut p = loose(back);
            let locks = asset.coiffure(&p).unwrap();
            let guides = locks.guides();
            // Nodes of a lock that have one of a lower layer right under them.
            let mut pairs = Vec::new();
            for (i, a) in guides.iter().enumerate() {
                for (j, b) in guides.iter().enumerate() {
                    if a.zone != Zone::Back || b.zone != Zone::Back || a.layer <= b.layer {
                        continue;
                    }
                    for (n, k) in (2..NODES).flat_map(|n| (1..NODES - 1).map(move |k| (n, k))) {
                        let way = b.rest[k + 1] - b.rest[k];
                        let away = a.rest[n] - b.rest[k];
                        let share = away.dot(way) / way.length_squared();
                        let away = away - way * share;
                        let height = away.dot(b.face[k]);
                        let aside = (away - b.face[k] * height).length();
                        if (0.0..1.0).contains(&share) && height > 0.003 && aside < 0.006 {
                            pairs.push((i, n, j, k, share));
                        }
                    }
                }
            }
            assert!(pairs.len() >= 8, "{back:?}: {} pairs", pairs.len());
            let mut solver = HairSolver::default();
            let mut least = f32::MAX;
            for tick_no in 0..480 {
                // The head swings while the figure runs.
                let time = tick_no as f32 / 240.0;
                p.head_yaw_deg = 25.0 * (7.0 * time).sin();
                p.action.root_y = 0.03 * (17.0 * time).sin().abs();
                tick(&mut solver, &asset, &p, &locks, &cfg, 3.0);
                let turn = locks.scene(&asset, &p).head.rotation;
                for &(i, n, j, k, share) in &pairs {
                    let [a, b] = [i, j].map(|i| &solver.at[i]);
                    let away = a[n] - b[k].lerp(b[k + 1], share);
                    least = least.min(away.dot(turn * guides[j].face[k]));
                }
            }
            // Less than half of the thickness of a lock.
            assert!(least > -0.0015, "{back:?}: {} mm under", -1000.0 * least);
        }
    }

    #[test]
    fn hair_comes_to_rest_where_it_lies_without_physics() {
        let cfg = SoftTissuePhysicsConfig::default();
        let asset = asset("female_canon.abcs");
        for (back, yaw) in [(Back::Bob, 34.0), (Back::Layers, 0.0), (Back::Long, 34.0)] {
            let mut p = loose(back);
            p.head_yaw_deg = yaw;
            let locks = asset.coiffure(&p).unwrap();
            let mut solver = HairSolver::default();
            for _ in 0..720 {
                tick(&mut solver, &asset, &p, &locks, &cfg, 0.0);
            }
            let mut found = Vec::new();
            solver.sample(&mut found);
            let still = locks.scene(&asset, &p).settle();
            let away = found
                .iter()
                .zip(&still)
                .map(|(a, b)| a[NODES - 1].distance(b[NODES - 1]));
            let most = away.fold(0.0, f32::max);
            assert!(most < 0.020, "{back:?} at {yaw}: {} mm", most * 1000.0);
        }
    }

    #[test]
    fn short_hair_rises_in_a_jump_and_does_not_turn_over() {
        let cfg = SoftTissuePhysicsConfig::default();
        let asset = asset("female_canon.abcs");
        for back in [Back::Crop, Back::Bob] {
            let mut p = loose(back);
            let locks = asset.coiffure(&p).unwrap();
            let mut solver = HairSolver::default();
            // How far the ends rise, as a share of the length. One that stands
            // out level has come up by all of it.
            let mut most = 0.0_f32;
            for tick_no in 0..360 {
                let time = (tick_no as f32 / 240.0 - 0.5).clamp(0.0, 0.5);
                p.action.root_y = 4.905 * time * (0.5 - time);
                tick(&mut solver, &asset, &p, &locks, &cfg, 0.0);
                let chains = solver.at.iter().zip(&solver.rest);
                for ((at, rest), g) in chains.zip(locks.guides()) {
                    if g.zone == Zone::Back {
                        let rise = at[NODES - 1].y - rest[NODES - 1].y;
                        most = most.max(rise / g.length());
                    }
                }
            }
            assert!((0.10..0.60).contains(&most), "{back:?}: {most}");
        }
    }

    #[test]
    fn hair_lags_behind_the_head_swings_past_and_comes_to_rest() {
        let cfg = SoftTissuePhysicsConfig::default();
        let asset = asset("female_canon.abcs");
        let mut p = long();
        let locks = asset.coiffure(&p).unwrap();
        let mut solver = HairSolver::default();
        let mut still = Vec3::ZERO;
        for _ in 0..240 {
            still = mean(&locks, &tick(&mut solver, &asset, &p, &locks, &cfg, 0.0));
        }
        // A quick step to the side.
        let mut path = Vec::new();
        for k in 1..=1400 {
            p.motion_sway_x = 0.10 * (k as f32 / 40.0).min(1.0);
            let tips = tick(&mut solver, &asset, &p, &locks, &cfg, 0.0);
            path.push(mean(&locks, &tips).x - still.x);
        }
        assert!(path[39] < 0.045, "tips stay behind: {}", path[39]);
        let far = path.iter().copied().fold(0.0, f32::max);
        assert!((0.103..0.170).contains(&far), "swings past: {far}");
        let end = path[path.len() - 1];
        assert!((end - 0.10).abs() < 0.004, "rests under the head: {end}");
        let last = &path[path.len() - 24..];
        assert!(last.windows(2).all(|w| (w[0] - w[1]).abs() < 2.0e-5));
    }

    #[test]
    fn wind_lifts_loose_hair_and_leaves_the_fringe_in_place() {
        let cfg = SoftTissuePhysicsConfig::default();
        let asset = asset("female_canon.abcs");
        let p = long();
        let locks = asset.coiffure(&p).unwrap();
        let run = |speed| {
            let mut solver = HairSolver::default();
            let mut tips = Vec::new();
            for _ in 0..600 {
                tips = tick(&mut solver, &asset, &p, &locks, &cfg, speed);
            }
            tips
        };
        let (calm, wind) = (run(0.0), run(2.5));
        let moved = |zone: Zone| {
            let all = locks.guides().iter().zip(calm.iter().zip(&wind));
            let all = all
                .filter(|(g, _)| g.zone == zone)
                .map(|(_, (a, b))| a.z - b.z);
            all.fold(0.0, f32::max)
        };
        assert!(moved(Zone::Back) > 0.06, "{}", moved(Zone::Back));
        assert!(moved(Zone::Fringe) < 0.025, "{}", moved(Zone::Fringe));
    }

    #[test]
    fn settings_reach_the_hair_and_switching_off_puts_it_back() {
        let asset = asset("female_canon.abcs");
        let mut p = long();
        let locks = asset.coiffure(&p).unwrap();
        // How far the tips fall behind a turn of the head.
        let lag = |cfg: SoftTissuePhysicsConfig| {
            let mut p = p.clone();
            let mut solver = HairSolver::default();
            tick(&mut solver, &asset, &p, &locks, &cfg, 0.0);
            let mut most = 0.0_f32;
            for k in 1..=60 {
                p.head_yaw_deg = 0.5 * k as f32;
                tick(&mut solver, &asset, &p, &locks, &cfg, 0.0);
                for (at, rest) in solver.at.iter().zip(&solver.rest) {
                    most = most.max(at[NODES - 1].distance(rest[NODES - 1]));
                }
            }
            most
        };
        let base = SoftTissuePhysicsConfig::default();
        let normal = lag(base);
        let with = |edit: fn(&mut SoftTissuePhysicsConfig)| {
            let mut cfg = base;
            edit(&mut cfg);
            lag(cfg)
        };
        assert!(with(|c| c.jiggle_scale = 0.0) < 0.35 * normal);
        assert!(with(|c| c.stiffness = 2.0) < normal);

        let mut solver = HairSolver::default();
        tick(&mut solver, &asset, &p, &locks, &base, 0.0);
        assert!(solver.sample(&mut p.hair_offsets) && !p.hair_offsets.is_empty());
        let off = SoftTissuePhysicsConfig {
            enabled: false,
            ..base
        };
        tick(&mut solver, &asset, &p, &locks, &off, 0.0);
        assert!(solver.sample(&mut p.hair_offsets) && p.hair_offsets.is_empty());
    }

    #[test]
    fn a_new_cut_keeps_swinging_and_a_new_place_does_not_whip() {
        let cfg = SoftTissuePhysicsConfig::default();
        let asset = asset("female_canon.abcs");
        let mut p = long();
        let mut solver = HairSolver::default();
        let locks = asset.coiffure(&p).unwrap();
        solver.impulse();
        for _ in 0..30 {
            tick(&mut solver, &asset, &p, &locks, &cfg, 0.0);
        }
        let speed = |s: &HairSolver| {
            let all = s.strands.iter().map(|s| s.speed[NODES - 1].length());
            all.fold(0.0, f32::max)
        };
        assert!(speed(&solver) > 0.1);
        p.hair.length += 0.02;
        let longer = asset.coiffure(&p).unwrap();
        assert!(!longer.is_same(&locks) && longer.guides().len() == locks.guides().len());
        tick(&mut solver, &asset, &p, &longer, &cfg, 0.0);
        assert!(speed(&solver) > 0.1, "an edit must not freeze the hair");
        // Moved across the room in one step.
        p.motion_sway_x = 1.0;
        let tips = tick(&mut solver, &asset, &p, &longer, &cfg, 0.0);
        assert!(speed(&solver) < 0.5);
        assert!((mean(&longer, &tips).x - 1.0).abs() < 0.05);
    }
}
