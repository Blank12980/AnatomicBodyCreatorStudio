//! Close-fitting garments for the canonical ABCS meshes. Cut the patterns in
//! bind space once. Store barycentric coordinates, never a second copy of the
//! rig or of the soft-tissue simulation.
use super::{
    edge_key, smoothstep01, EvaluatedSculptedSubmesh, EvaluatedVertex, SculptedSubmesh,
    SubmeshLayer, Vec3,
};
use std::collections::HashMap;

mod hem;
use hem::Hems;

// Pattern measurements below are in millimetres on the canonical body.
// Positive distance lies inside the pattern. Round the intersections at the
// sling, the bridge, and the junctions between straps and cups.
fn join(a: f32, b: f32, radius: f32) -> f32 {
    let t = (1.0 - (a - b).abs() / radius).max(0.0);
    a.max(b) + 0.25 * radius * t * t
}

fn bra(p: Vec3) -> f32 {
    let x = p.x.abs();
    let front = smoothstep01((p.z + 20.0) / 78.0);
    let band_base = 1156.0 - front * 12.0;
    let band = (p.y - band_base).min(1191.0 - front * 18.0 - p.y);
    let inside =
        1184.0 + 48.0 * smoothstep01((x - 3.0) / 42.0) + 0.66 * x + 0.6 * (x - 76.0).max(0.0);
    let outside = 1305.0 - (x - 96.0) * 2.05;
    let armhole = -join(-outside, -(1214.0 + 1.11 * p.z), 38.0);
    let neckline = -join(-inside, -armhole, 30.0);
    let cup = ((neckline - p.y) * 0.65).min(p.y - 1157.0);
    let strap_x = 83.0 + 14.0 * smoothstep01((p.z + 95.0) / 125.0);
    let strap = (6.3 - (x - strap_x).abs()).min(p.y - 1170.0);
    // The inner arms pass through the band height in the canonical A-pose.
    join(join(band, cup, 18.0), strap, 14.0).min(146.0 - x)
}

fn briefs(p: Vec3) -> f32 {
    let front = smoothstep01((p.z + 73.0) / 132.0);
    let hip = (p.x.abs() / 157.0).min(1.0);
    let belt = 966.0 - front * 20.0 + 28.0 * hip * hip;
    // Higher arch in front, more fabric over the seat, and a continuous gusset.
    let rise = 129.0 * smoothstep01((hip + 0.09) / 1.07);
    let arch = 820.0 + rise - (1.0 - front) * 45.0 * (1.0 - hip * hip);
    (belt - p.y).min(p.y - join(841.0, arch, 24.0))
}

/// A point of cloth over one triangle of the skin.
#[derive(Clone, Copy, Debug)]
pub(super) struct Binding {
    pub tri: [u32; 3],
    pub weights: Vec3,
    edge: f32,
}

impl Binding {
    /// Place and normal on the posed skin. The skin between the control
    /// vertices is refined to a curve. Follow it instead of cutting across the
    /// chord, outwards only. Tangent planes overshoot the arc by two.
    pub fn on(&self, body: &[EvaluatedVertex]) -> (Vec3, Vec3) {
        let [a, c, d] = self.tri.map(|i| &body[i as usize]);
        let w = self.weights;
        let normal = (a.normal * w.x + c.normal * w.y + d.normal * w.z).normalize_or_zero();
        let flat = a.pos * w.x + c.pos * w.y + d.pos * w.z;
        let bulge = [(a, w.x), (c, w.y), (d, w.z)]
            .into_iter()
            .map(|(v, w)| v.normal * ((v.pos - flat).dot(v.normal) * w))
            .sum::<Vec3>();
        (
            flat + normal * (0.56 * bulge.dot(normal)).clamp(0.0, 0.005),
            normal,
        )
    }

    pub fn rest(&self, body: &SculptedSubmesh) -> Vec3 {
        let [a, c, d] = self.tri.map(|i| body.vertices[i as usize].pos);
        a * self.weights.x + c * self.weights.y + d * self.weights.z
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Panel {
    shell_ease: f32,
    /// Plain cloth in the colour of the outfit instead of black.
    dyed: bool,
    athletic_uv: Vec<super::Vec2>,
    /// Coordinates in the painted atlas, for patterns that have them.
    atlas_uv: Vec<super::Vec2>,
    /// Vertex that carries a trim.
    pub(super) mark: usize,
    pub(super) bindings: Vec<Binding>,
    pub(super) indices: Vec<u32>,
    /// Empty for cloth that is draped, which is smoothed as a whole.
    hems: Hems,
}

impl Panel {
    pub(super) fn fit(
        &self,
        body: &[EvaluatedVertex],
        outfit: [f32; 4],
    ) -> EvaluatedSculptedSubmesh {
        let mut vertices: Vec<_> = self
            .bindings
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let [a, c, d] = b.tri.map(|i| &body[i as usize]);
                let w = b.weights;
                let (surface, normal) = b.on(body);
                let piping = 1.0 - smoothstep01(b.edge / 4.5);
                let suit = self.athletic_uv.get(i);
                // The thigh rolls out beyond the chord of the coarse pattern
                // near the hem. Give it extra ease, fading to zero at the hip.
                let ease = suit.map_or(0.0, |uv| 0.0014 * smoothstep01((0.34 - uv.y) / 0.19));
                let color = if suit.is_some() || self.dyed {
                    outfit
                } else {
                    [0.006, 0.0062, 0.0075, 1.0]
                };
                EvaluatedVertex {
                    pos: surface + normal * (0.0024 + self.shell_ease + ease + 0.0007 * piping),
                    normal,
                    uv: suit
                        .copied()
                        .unwrap_or_else(|| a.uv * w.x + c.uv * w.y + d.uv * w.z),
                    color,
                    layer_id: 4.0,
                    material_id: 19,
                    // Negative intervals encode the pattern and distance from
                    // its edge (metres). Positive values retain the face mask.
                    face_mask: (if suit.is_some() { -0.50 } else { -0.01 })
                        - b.edge.min(240.0) * 0.001,
                    tension: a.tension * w.x + c.tension * w.y + d.tension * w.z,
                    part_id: 20,
                }
            })
            .collect();
        self.hems.even(&mut vertices);
        // The fitted-clothing renderer already supplies fabric normals and
        // picking. No extra ABCS layer or material slot is necessary.
        EvaluatedSculptedSubmesh {
            name: BASE.into(),
            layer: SubmeshLayer::L3OutfitAthletic,
            material_id: 19,
            vertices,
            indices: self.indices.clone(),
        }
    }
}

impl Panel {
    /// The same cloth with edges that stay even on any body.
    pub(super) fn hemmed(self, body: &SculptedSubmesh) -> Self {
        Self {
            hems: Hems::find(&self.bindings, &self.indices, body),
            ..self
        }
    }

    /// The same cloth in the colour of the outfit, a little off the skin.
    pub(super) fn dyed(self, ease: f32) -> Self {
        Self {
            shell_ease: ease,
            dyed: true,
            ..self
        }
    }

    fn rest(&self, body: &SculptedSubmesh) -> Vec<Vec3> {
        self.bindings
            .iter()
            .map(|b| b.rest(body) * 1000.0)
            .collect()
    }

    /// The same fit for the painted atlas.
    pub(super) fn paint(&self, body: &[EvaluatedVertex]) -> EvaluatedSculptedSubmesh {
        let mut piece = self.fit(body, [1.0; 4]);
        piece.material_id = 20;
        for (v, uv) in piece.vertices.iter_mut().zip(&self.atlas_uv) {
            v.uv = *uv;
            v.material_id = 20;
            v.face_mask = 0.0;
            v.color = [1.0; 4];
        }
        piece
    }
}

/// Knee socks for the painted costume. U is mirrored about the shin, so the
/// drawing needs no seam.
pub(super) fn hose(body: &SculptedSubmesh, knee: Vec3, ankle: Vec3) -> [Panel; 2] {
    let cuff = |p: Vec3| 398.0 - p.y + 0.10 * p.z;
    let sides: [fn(Vec3) -> f32; 2] = [
        |p| (398.0 - p.y + 0.10 * p.z).min(p.x),
        |p| (398.0 - p.y + 0.10 * p.z).min(-p.x),
    ];
    [0, 1].map(|i| {
        let side = if i == 0 { 1.0 } else { -1.0 };
        let mut panel = cut_panel::<PAINTED>(body, 0.0, 430.0, sides[i]);
        panel.shell_ease = 0.0006;
        let rest = panel.rest(body);
        panel.atlas_uv = rest
            .iter()
            .map(|&p| {
                let q = Vec3::new(p.x * side, p.y, p.z);
                let axis = ankle.lerp(knee, ((q.y - ankle.y) / (knee.y - ankle.y)).clamp(0.0, 1.0));
                let a = (q.x - axis.x).atan2(q.z - axis.z).abs();
                let v = cuff(p) / 330.0;
                super::couture::Tile::Sock.uv(0.5 + 0.5 * a / std::f32::consts::PI, v)
            })
            .collect();
        let trim = Vec3::new(side * 200.0, 340.0, 0.0);
        panel.mark = (0..rest.len())
            .min_by(|&a, &b| {
                let score = |i: usize| (rest[i] - trim).length();
                score(a).total_cmp(&score(b))
            })
            .unwrap_or(0);
        panel
    })
}

pub(super) fn athletic_suit(p: Vec3) -> f32 {
    let x = p.x.abs();
    let front = smoothstep01((p.z + 67.) / 120.);
    let neck = (p.y - (1375. - 55. * front)) / 78.;
    let opening = (x / 70.).powi(2) + (1. - neck).max(0.).powi(2) - 1.;
    let shoulder = 121. - 14. * smoothstep01((-p.z - 22.) / 72.);
    let armhole = 176.
        - (176. - shoulder) * smoothstep01((p.y - 1120.) / 211.)
        - 20. * bell_armhole(p + Vec3::Y * 74.);
    (opening * 39.)
        .min(armhole - x)
        .min(p.y - 744. - 8. * smoothstep01(x / 169.))
}

/// Name of a layer that lies on the skin.
pub(super) const BASE: &str = "Fitted base";

/// Places well inside the painted base layer, and under a jacket with sleeves
/// from its throat down and outwards from its collar.
pub(super) fn covered(p: Vec3, slip: bool, sleeves: bool) -> bool {
    let x = p.x.abs();
    let collar = if x > 60.0 {
        1430.0 + 4.0 * (x - 60.0)
    } else {
        (1390.0 - 3.0 * (60.0 - x)).max(1330.0)
    };
    (slip && x < 182.0 && athletic_suit(p) > 14.0) || (sleeves && p.y > 1130.0 && p.y < collar)
}

/// Base layer of the painted costume.
pub(super) fn slip(body: &SculptedSubmesh) -> Panel {
    fitted(
        body,
        cut_panel::<PAINTED>(body, 711., 1440., athletic_suit),
        true,
    )
}

// Curved neck and armholes cut across the skin topology in bind space.
pub(super) fn athletic(body: &SculptedSubmesh, female: bool) -> Panel {
    let panel = if female {
        cut_panel::<GRID>(body, 711., 1440., athletic_suit)
    } else {
        cut_panel::<GRID>(body, 760.0, 1540.0, |p| {
            let x = p.x.abs();
            let front = smoothstep01((p.z + 65.0) / 118.0);
            let neck = (p.y - (1452.0 - 51.0 * front)) / 90.0;
            // Roll the straps out over the trapezius, clear of the neck.
            let neck_width = 87.0 + 20.0 * smoothstep01((p.y - 1460.0) / 65.0);
            let opening = (x / neck_width).powi(2) + (1.0 - neck).max(0.0).powi(2) - 1.0;
            let shoulder = 150.0 - 19.0 * smoothstep01((-p.z - 20.0) / 95.0);
            let side = 179.0 - (179.0 - shoulder) * smoothstep01((p.y - 1260.0) / 160.0);
            let width = side - 23.0 * bell_armhole(p);
            (opening * 40.0)
                .min(width - x)
                .min(p.y - 777.0 - 14.0 * smoothstep01(x / 155.0))
        })
    };
    fitted(body, panel, female)
}

fn fitted(body: &SculptedSubmesh, mut panel: Panel, female: bool) -> Panel {
    if female {
        panel.shell_ease = 0.0016;
    }
    // Align the inlays to the garment at rest, including across body UV seams.
    panel.athletic_uv = panel
        .bindings
        .iter()
        .map(|b| {
            let p = b.rest(body);
            super::Vec2::new(p.x + 0.5, p.y - 0.7)
        })
        .collect();
    // Painted shorts mirror their stripe about the outer seam of each leg.
    panel.atlas_uv = panel
        .rest(body)
        .iter()
        .map(|p| {
            let a = p.z.atan2(p.x.abs() - 86.0).abs();
            let u = 0.5 - 0.5 * a / std::f32::consts::PI;
            super::couture::Tile::Shorts.uv(u, (1000.0 - p.y) / 252.0)
        })
        .collect();
    panel
}

fn bell_armhole(p: Vec3) -> f32 {
    (-((p.y - 1355.0) / 93.0).powi(2) - ((p.z + 8.0) / 67.0).powi(2)).exp()
}

pub(super) fn cut(body: &SculptedSubmesh) -> [Panel; 2] {
    [
        cut_panel::<GRID>(body, 1130.0, 1400.0, bra),
        cut_panel::<GRID>(body, 810.0, 1000.0, briefs),
    ]
}

// Split each source triangle into a regular grid so a narrow strap can pass
// between two skin vertices. The four welded IDs uniquely identify a grid
// point on either side of a shared edge, including UV seams.
const GRID: usize = 4;
/// Painted pieces draw their detail, so a wider grid is enough for the cut.
const PAINTED: usize = 2;

/// A corner of the grid, or a point where a pattern line crosses it.
#[derive(Clone, Copy)]
struct Sample<const K: usize> {
    id: u32,
    weights: Vec3,
    /// From each line of the pattern.
    distance: [f32; K],
}

#[derive(Default)]
struct Cutter<const N: usize, const K: usize> {
    samples: HashMap<[u32; N], u32>,
    /// Ids of the points on the lines, counted down from the top.
    crossings: HashMap<(u64, usize), u32>,
    verts: HashMap<u32, u32>,
    panel: Panel,
    polygon: Vec<Sample<K>>,
    spare: Vec<Sample<K>>,
}

impl<const N: usize, const K: usize> Cutter<N, K> {
    // One line after the other, so that two of them meet in a sharp corner.
    fn clip(&mut self, tri: [u32; 3], corners: [Sample<K>; 3]) {
        self.polygon.clear();
        self.polygon.extend(corners);
        for line in 0..K {
            self.spare.clear();
            for i in 0..self.polygon.len() {
                let a = self.polygon[i];
                let b = self.polygon[(i + 1) % self.polygon.len()];
                let (from, to) = (a.distance[line], b.distance[line]);
                if from >= 0.0 {
                    self.spare.push(a);
                }
                if (from >= 0.0) != (to >= 0.0) {
                    let next = u32::MAX - self.crossings.len() as u32;
                    let key = (edge_key(a.id, b.id), line);
                    let id = *self.crossings.entry(key).or_insert(next);
                    let t = from / (from - to);
                    let mut distance: [f32; K] = std::array::from_fn(|k| {
                        a.distance[k] + (b.distance[k] - a.distance[k]) * t
                    });
                    distance[line] = 0.0;
                    self.spare.push(Sample {
                        id,
                        weights: a.weights.lerp(b.weights, t),
                        distance,
                    });
                }
            }
            std::mem::swap(&mut self.polygon, &mut self.spare);
        }
        if self.polygon.len() < 3 {
            return;
        }
        let (bindings, verts) = (&mut self.panel.bindings, &mut self.verts);
        let mut vertex = |p: &Sample<K>| {
            *verts.entry(p.id).or_insert_with(|| {
                bindings.push(Binding {
                    tri,
                    weights: p.weights,
                    edge: p.distance.into_iter().fold(f32::INFINITY, f32::min),
                });
                bindings.len() as u32 - 1
            })
        };
        let first = vertex(&self.polygon[0]);
        let mut last = vertex(&self.polygon[1]);
        for p in &self.polygon[2..] {
            let next = vertex(p);
            self.panel.indices.extend([first, last, next]);
            last = next;
        }
    }
}

fn cut_panel<const N: usize>(
    body: &SculptedSubmesh,
    low: f32,
    high: f32,
    distance: impl Fn(Vec3) -> f32,
) -> Panel {
    let outside = |tri: [u32; 3]| {
        tri.iter().all(|&i| {
            let p = body.vertices[i as usize].pos * 1000.0;
            p.y < low || p.y > high || p.x.abs() > 182.0
        })
    };
    cut_cloth::<N, 1>(body, outside, |p| [distance(p)]).hemmed(body)
}

/// Cuts the skin along the zero lines of a pattern, given in millimetres of
/// the bind pose. Triangles that lie `outside` as a whole are skipped.
pub(super) fn cut_cloth<const N: usize, const K: usize>(
    body: &SculptedSubmesh,
    outside: impl Fn([u32; 3]) -> bool,
    distance: impl Fn(Vec3) -> [f32; K],
) -> Panel {
    let mut cutter = Cutter::<N, K>::default();
    let mut row = vec![
        Sample {
            id: 0,
            weights: Vec3::ZERO,
            distance: [0.0; K],
        };
        N + 1
    ];
    for face in body.indices.chunks_exact(3) {
        let tri = [face[0], face[1], face[2]];
        if outside(tri) {
            continue;
        }
        let points = tri.map(|i| body.vertices[i as usize].pos * 1000.0);
        let weld = tri.map(|i| body.seam_weld_groups[i as usize]);
        for i in 0..=N {
            let mut prev = row[0];
            for j in 0..=N - i {
                let mut key = [weld[0]; N];
                key[..i].fill(weld[1]);
                key[i..i + j].fill(weld[2]);
                key.sort_unstable();
                let next = cutter.samples.len() as u32;
                let id = *cutter.samples.entry(key).or_insert(next);
                let weights = Vec3::new((N - i - j) as f32, i as f32, j as f32) / N as f32;
                let p = points[0] * weights.x + points[1] * weights.y + points[2] * weights.z;
                let current = Sample {
                    id,
                    weights,
                    distance: distance(p),
                };
                if i > 0 {
                    cutter.clip(tri, [row[j], current, row[j + 1]]);
                    if j > 0 {
                        cutter.clip(tri, [prev, current, row[j]]);
                    }
                }
                row[j] = current;
                prev = current;
            }
        }
    }
    cutter.panel
}
