//! Which lock lies on which. The cut lays the locks of a layer like tiles and
//! the layers on each other. Hair keeps this order at rest in any pose and
//! while it flies.
use super::{Guide, HairChain, Quat, Zone, NODES};
use std::f32::consts::{PI, TAU};
use studio_math::{Vec2, Vec3};

/// Room that two locks may lose while they lie on each other.
const AIR: f32 = 0.0005;
/// How much a lock rises on a neighbour of its layer that comes closer.
const SLOPE: f32 = 0.15;
/// What is left of the way between two neighbours at the least.
const CLOSE: f32 = 0.6;

/// A node of one lock and the place on another one that it lies next to. The
/// other lock may be longer, so the place is mostly between two of its nodes.
/// The upper of the two stays on the lower one. They may fan apart or slip
/// along each other.
#[derive(Clone, Debug)]
struct Neighbour {
    node: usize,
    other: usize,
    /// The node over the place and the share of the way to the next one.
    from: usize,
    share: f32,
    /// Locks of one layer lie side by side.
    beside: bool,
    /// One for the upper lock, minus one for the lower one.
    side: f32,
    /// How far the node lies out of the other lock, and beside it.
    height: f32,
    aside: f32,
}

/// The way out of the hair and the way across the other lock.
type Axes = [Vec3; 2];

/// How a lock runs at a node.
fn along(chain: &HairChain, k: usize) -> Vec3 {
    (chain[(k + 1).min(NODES - 1)] - chain[k.saturating_sub(1)]).normalize_or(Vec3::NEG_Y)
}

/// Directions next to a way: out of the hair and across.
fn upright(along: Vec3, out: Vec3) -> Axes {
    let up = (out - along * out.dot(along)).normalize_or(out);
    [up, along.cross(up)]
}

/// The flat side of a lock whose node `k` has turned to another `way` without
/// a turn about itself.
fn carried(guide: &Guide, k: usize, way: Vec3, head: Quat) -> Vec3 {
    Quat::from_rotation_arc(head * along(&guide.rest, k), way) * (head * guide.face[k])
}

/// A way as seen from above.
fn flat(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

impl Neighbour {
    /// None if the lock does not lie next to the other one there.
    fn find(
        (lock, first): (usize, &Guide),
        (other, second): (usize, &Guide),
        node: usize,
    ) -> Option<Self> {
        let p = first.rest[node];
        let near = (0..NODES - 1).map(|from| {
            let (a, b) = (second.rest[from], second.rest[from + 1]);
            let share = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            (from, share, p.distance(a.lerp(b, share)))
        });
        let (from, share, span) = near.min_by(|a, b| a.2.total_cmp(&b.2))?;
        let mut new = Self {
            node,
            other,
            from,
            share,
            beside: first.layer == second.layer,
            side: 0.0,
            height: 0.0,
            aside: 0.0,
        };
        let away = p - new.place(&second.rest);
        let way = (second.rest[from + 1] - second.rest[from]).normalize_or(Vec3::NEG_Y);
        let width = second.width[from] + (second.width[from + 1] - second.width[from]) * share;
        // The points of two neighbours do not touch, but they belong together.
        let touch = first.width[node] + width + 0.006;
        let reach = if new.beside {
            touch.max(0.9 * (first.widest() + second.widest()))
        } else {
            touch
        };
        // Over the root or past the end there is nothing beside it.
        if away.dot(way).abs() > 0.003 || span > reach {
            return None;
        }
        let [up, across] = upright(way, first.face[node] + new.place(&second.face));
        (new.height, new.aside) = (away.dot(up), away.dot(across));
        // In a layer the later lock lies on the one before.
        let over = if !new.beside {
            f32::from(first.layer) - f32::from(second.layer)
        } else if first.zone == Zone::Back {
            lock as f32 - other as f32
        } else {
            new.height
        };
        if over.abs() > 0.001 && span < touch {
            new.side = over.signum();
        }
        Some(new)
    }

    fn place(&self, other: &HairChain) -> Vec3 {
        other[self.from].lerp(other[self.from + 1], self.share)
    }

    /// The way a node at `p` has to go to get clear of the other lock.
    fn push(&self, p: Vec3, other: &HairChain, [up, across]: Axes, scale: f32) -> Vec3 {
        let away = p - self.place(other);
        let (height, aside) = (away.dot(up), away.dot(across) * self.aside.signum());
        let (least, far) = (
            self.side * self.height * scale - AIR,
            self.aside.abs() * scale,
        );
        // Neighbours that come closer climb on each other.
        let (climb, part) = if self.beside {
            (
                SLOPE * (far - aside).max(0.0),
                (CLOSE * far - aside).max(0.0),
            )
        } else {
            (0.0, 0.0)
        };
        let lift = (least + climb - self.side * height).max(0.0);
        up * (lift * self.side) + across * (part * self.aside.signum())
    }
}

/// The order of all locks of a hairstyle.
#[derive(Clone, Debug, Default)]
pub struct Order {
    /// For each lock what its nodes lie next to.
    around: Vec<Vec<Neighbour>>,
    /// For each lock the lower ones with a node under it, and the number of
    /// that node in their list.
    under: Vec<Vec<[usize; 2]>>,
    /// The angle at which each node was cut between the neighbours of its
    /// layer.
    cut: Vec<Twist>,
}

/// Angles about a lock at its nodes.
pub(super) type Twist = [f32; NODES];

/// Directions next to all neighbours of all locks.
pub struct Lie(Vec<Vec<Axes>>);

impl Order {
    pub(super) fn of(guides: &[Guide]) -> Self {
        let all = || guides.iter().enumerate();
        let around = |one: (usize, &Guide)| {
            if matches!(one.1.zone, Zone::Fringe | Zone::Crest) {
                return Vec::new();
            }
            let others = all().filter(|other| other.0 != one.0 && other.1.zone == one.1.zone);
            others
                .flat_map(|other| (1..NODES).filter_map(move |k| Neighbour::find(one, other, k)))
                .collect()
        };
        let around: Vec<Vec<Neighbour>> = all().map(around).collect();
        let mut under = vec![Vec::new(); guides.len()];
        for (i, list) in around.iter().enumerate() {
            for (k, n) in list.iter().enumerate() {
                if n.side < 0.0 && i < n.other {
                    under[n.other].push([i, k]);
                }
            }
        }
        let order = Self {
            around,
            under,
            cut: Vec::new(),
        };
        let rest: Vec<_> = guides.iter().map(|g| g.rest).collect();
        let between = |(i, g)| order.between((i, g), &rest, Quat::IDENTITY);
        let cut = all().map(|one| between(one).map(Option::unwrap_or_default));
        Self {
            cut: cut.collect(),
            ..order
        }
    }

    /// The angle about each node at which the lock lies flat between its
    /// neighbours of the same layer, counted from how it would lie if it had
    /// come there on its own. None without any neighbour.
    fn between(
        &self,
        (lock, guide): (usize, &Guide),
        chains: &[HairChain],
        head: Quat,
    ) -> [Option<f32>; NODES] {
        let chain = &chains[lock];
        let mut sum = [Vec3::ZERO; NODES];
        for n in self.around[lock].iter().filter(|n| n.beside) {
            sum[n.node] += (chain[n.node] - n.place(&chains[n.other])) * n.aside.signum();
        }
        std::array::from_fn(|k| {
            let way = along(chain, k);
            let up = sum[k].cross(way).try_normalize()?;
            let [plain, across] = upright(way, carried(guide, k, way, head));
            Some(up.dot(across).atan2(up.dot(plain)))
        })
    }

    /// How far a lock turns about itself to lie flat on what carries it and
    /// its neighbours.
    pub(super) fn twist(
        &self,
        (lock, guide): (usize, &Guide),
        chains: &[HairChain],
        head: Quat,
    ) -> Twist {
        /// Hair gives way before it lies on its edge.
        const MOST: f32 = 1.0;
        let mut turns = [0.0; NODES];
        for (k, now) in self
            .between((lock, guide), chains, head)
            .into_iter()
            .enumerate()
        {
            // Where nothing lies beside a lock it goes on as before.
            turns[k] = match now {
                Some(now) => {
                    let turn = now - self.cut[lock][k];
                    (turn + PI).rem_euclid(TAU) - PI
                }
                None => turns[k.saturating_sub(1)],
            }
            .clamp(-MOST, MOST);
        }
        std::array::from_fn(|k| match k {
            // The root is held by the head.
            0 => 0.0,
            _ => 0.25 * (turns[k - 1] + turns[(k + 1).min(NODES - 1)]) + 0.5 * turns[k],
        })
    }

    /// The directions between the locks where `chains` lie at rest.
    pub(super) fn lie(&self, guides: &[Guide], chains: &[HairChain], head: Quat) -> Lie {
        let faces: Vec<HairChain> = guides
            .iter()
            .enumerate()
            .map(|(i, guide)| {
                let twist = self.twist((i, guide), chains, head);
                std::array::from_fn(|k| {
                    let way = along(&chains[i], k);
                    let (s, c) = twist[k].sin_cos();
                    let [up, across] = upright(way, carried(guide, k, way, head));
                    up * c + across * s
                })
            })
            .collect();
        let axes = |(i, around): (usize, &Vec<Neighbour>)| {
            let axes = |n: &Neighbour| {
                let other = &chains[n.other];
                let way = (other[n.from + 1] - other[n.from]).normalize_or(Vec3::NEG_Y);
                upright(way, faces[i][n.node] + n.place(&faces[n.other]))
            };
            around.iter().map(axes).collect()
        };
        Lie(self.around.iter().enumerate().map(axes).collect())
    }

    /// The same for hair that flies. What stays behind a turn of the head still
    /// faces away from it.
    #[must_use]
    pub fn turned(&self, lie: &Lie, rest: &[HairChain], now: &[HairChain], head: Vec3) -> Lie {
        let turn = |(i, (around, axes)): (usize, (&Vec<Neighbour>, &Vec<Axes>))| {
            let turn = |(n, axes): (&Neighbour, &Axes)| {
                let bearing = |chains: &[HairChain]| {
                    let both = chains[i][n.node] + n.place(&chains[n.other]);
                    flat(both - 2.0 * head).normalize_or(Vec2::Y)
                };
                let (was, is) = (bearing(rest), bearing(now));
                let (c, s) = (was.dot(is), was.perp_dot(is));
                axes.map(|v| Vec3::new(v.x * c - v.z * s, v.y, v.x * s + v.z * c))
            };
            around.iter().zip(axes).map(turn).collect()
        };
        Lie(self
            .around
            .iter()
            .zip(&lie.0)
            .enumerate()
            .map(turn)
            .collect())
    }

    /// Moves locks that have sunk into each other apart, each of them by half.
    pub fn part(&self, chains: &mut [HairChain], lie: &Lie, scale: f32) {
        for (i, (around, axes)) in self.around.iter().zip(&lie.0).enumerate() {
            for (n, &axes) in around.iter().zip(axes) {
                let push = n.push(chains[i][n.node], &chains[n.other], axes, scale);
                if push == Vec3::ZERO {
                    continue;
                }
                // The root is held by the head.
                let upper = if n.from == 0 { 0.0 } else { 1.0 - n.share };
                let lower = n.share;
                let shift = push / (1.0 + upper * upper + lower * lower);
                chains[i][n.node] += shift;
                let other = &mut chains[n.other];
                other[n.from] -= shift * upper;
                other[n.from + 1] -= shift * lower;
            }
        }
    }

    /// Where the node `k` of a lock that hangs in `chain` has to lie. The locks
    /// `below` it have found their place.
    #[must_use]
    pub fn on_top(
        &self,
        (lock, k): (usize, usize),
        chain: &HairChain,
        below: &[HairChain],
        lie: &Lie,
        scale: f32,
    ) -> Vec3 {
        let mut p = chain[k];
        for (n, &axes) in self.around[lock].iter().zip(&lie.0[lock]) {
            if n.node == k && n.side > 0.0 {
                if let Some(other) = below.get(n.other) {
                    p += n.push(p, other, axes, scale);
                }
            }
        }
        // Long locks have few nodes, so a lower one can come up between two.
        for &[other, number] in &self.under[lock] {
            let n = &self.around[other][number];
            let mut own = *chain;
            own[k] = p;
            let share = if n.from + 1 == k && n.share >= 0.5 {
                n.share
            } else if n.from == k && n.share < 0.5 {
                // The part that follows comes along.
                own[k + 1] += p - chain[k];
                1.0
            } else {
                continue;
            };
            let axes = lie.0[other][number];
            p -= n.push(below[other][n.node], &own, axes, scale) / share;
        }
        p
    }
}
