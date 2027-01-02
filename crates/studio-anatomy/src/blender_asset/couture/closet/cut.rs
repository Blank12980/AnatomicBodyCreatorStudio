//! Cutting. Every panel of a garment is a piece of the skin inside a pattern
//! line. Panels are sewn where their lines meet, all other edges stay open.
use super::super::super::shelf::Shelf;
use super::super::super::underwear::{cut_cloth, Binding};
use super::super::super::{CausalDeformParams, SculptedCharacterAsset, SculptedSubmesh};
use super::measure::{Measure, Spot};
use super::pattern::Garment;
use super::trims::Trimmings;
use super::{joined, shoes, Part, Vec2, Vec3};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::sync::Arc;

/// Cloth farther than this from an open edge has no lining to show.
pub(super) const TURNED: f32 = 46.0;

/// Where arms and legs end on the sheet. Cloth goes no further than a limb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Limbs {
    /// Way along each arm, two at a wrist.
    arms: [f32; 2],
    /// Height of the end of each leg.
    legs: [f32; 2],
}

impl Limbs {
    fn of(asset: &SculptedCharacterAsset, params: &CausalDeformParams, sheet: &[Spot]) -> Self {
        let mut out = Self {
            arms: [9.0; 2],
            legs: [-900.0; 2],
        };
        for (limb, end) in asset.ends(params.limb_presence) {
            // The rounded end begins at the first vertex beyond the cut.
            for s in end.lost().filter_map(|i| sheet.get(i as usize)) {
                if limb < 2 {
                    out.arms[limb] = out.arms[limb].min(s.arm.t - 0.02);
                } else {
                    out.legs[limb - 2] = out.legs[limb - 2].max(s.p.y + 5.0);
                }
            }
        }
        out
    }

    /// Way to the end of the limb in millimetres, negative beyond it.
    fn left(&self, s: &Spot) -> f32 {
        let side = usize::from(s.right);
        if s.sleeve() > 0.0 {
            (self.arms[side] - s.arm.t) * 255.0
        } else {
            s.p.y - self.legs[side]
        }
    }

    pub fn has_foot(&self, right: bool) -> bool {
        self.legs[usize::from(right)] < 0.0
    }
}

/// Something that is known at every place of the sheet.
type Drawn<'a, T> = Box<dyn Fn(&Spot) -> T + Sync + 'a>;

/// One panel of a pattern.
pub(super) struct Panel<'a> {
    pub part: Part,
    /// Distance from every pattern line in millimetres, positive inside.
    /// Lines that cross each other have an entry of their own.
    pub inside: Drawn<'a, [f32; 3]>,
    pub uv: Drawn<'a, Vec2>,
}

#[derive(Clone, Debug)]
pub(super) struct Point {
    pub on: Binding,
    pub spot: Spot,
    /// Way to the nearest open edge, no more than [`TURNED`].
    pub hem: f32,
    /// Neighbours along an open edge.
    pub rim: Option<[u32; 2]>,
    /// Way below the skin this point was cut from, for cloth that hangs on.
    pub below: f32,
}

/// The part of a garment that one submesh shows.
#[derive(Clone, Debug)]
pub(super) struct Piece {
    pub part: Part,
    /// Point and paint of every vertex.
    pub corners: Vec<(u32, Vec2)>,
    pub tris: Vec<[u32; 3]>,
    /// Open edges in the order of their triangles.
    pub open: Vec<[u32; 2]>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Cut {
    pub points: Vec<Point>,
    pub pieces: Vec<Piece>,
    start: Vec<u32>,
    links: Vec<u32>,
}

/// Joins points that lie in one place of the bind pose.
#[derive(Default)]
struct Pins {
    cells: HashMap<[i32; 3], Vec<u32>>,
    places: Vec<Vec3>,
}

impl Pins {
    const CELL: f32 = 0.25;
    const NEAR: f32 = 0.02;

    fn pin(&mut self, p: Vec3) -> (u32, bool) {
        let cell = |p: Vec3| (p / Self::CELL).floor().as_ivec3().to_array();
        let (low, high) = (cell(p - Self::NEAR), cell(p + Self::NEAR));
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                for z in low[2]..=high[2] {
                    let here = self.cells.get(&[x, y, z]).into_iter().flatten();
                    for &i in here {
                        if self.places[i as usize].distance(p) < Self::NEAR {
                            return (i, false);
                        }
                    }
                }
            }
        }
        let id = self.places.len() as u32;
        self.places.push(p);
        self.cells.entry(cell(p)).or_default().push(id);
        (id, true)
    }
}

impl Cut {
    pub fn new(
        body: &SculptedSubmesh,
        measure: &Measure,
        sheet: &[Spot],
        limbs: Limbs,
        garment: &Garment,
    ) -> Self {
        let mut panels = garment.panels();
        for panel in &mut panels {
            let whole = std::mem::replace(&mut panel.inside, Box::new(|_| [0.0; 3]));
            panel.inside = Box::new(move |s| {
                let [a, b, c] = whole(s);
                [a, b, c.min(limbs.left(s))]
            });
        }
        let panels = &panels;
        let cloths: Vec<_> = std::thread::scope(|s| {
            let work: Vec<_> = panels
                .iter()
                .map(|panel| s.spawn(move || Self::panel(body, measure, sheet, panel)))
                .collect();
            work.into_iter().map(joined).collect()
        });
        let mut pins = Pins::default();
        let mut out = Self::default();
        for (panel, cloth) in panels.iter().zip(cloths) {
            let corners: Vec<_> = cloth
                .bindings
                .iter()
                .map(|&on| {
                    let rest = on.rest(body) * 1000.0;
                    let spot = measure.spot(rest);
                    let (id, new) = pins.pin(rest);
                    if new {
                        out.points.push(Point {
                            on,
                            spot,
                            hem: TURNED,
                            rim: None,
                            below: 0.0,
                        });
                    }
                    (id, (panel.uv)(&spot))
                })
                .collect();
            let whole = |t: &[u32; 3]| {
                let [a, b, c] = t.map(|i| corners[i as usize].0);
                a != b && b != c && c != a
            };
            let tris = cloth
                .indices
                .chunks_exact(3)
                .map(|t| [t[0], t[1], t[2]])
                .filter(whole)
                .collect();
            out.pieces.push(Piece {
                part: panel.part,
                corners,
                tris,
                open: Vec::new(),
            });
        }
        out.join();
        if let Some([edge, end]) = garment.beyond() {
            out.lengthen(panels, &mut pins.places, edge, end);
            out.join();
        }
        out.measure_hems(&pins.places);
        for piece in std::mem::take(&mut out.pieces) {
            out.sort_parts(piece, garment);
        }
        out
    }

    /// Lets the cloth hang on below an edge where the skin ends or divides.
    fn lengthen(&mut self, panels: &[Panel], places: &mut Vec<Vec3>, edge: f32, end: f32) {
        const STEP: f32 = 13.0;
        let rows = ((edge - end) / STEP).ceil().max(1.0) as usize;
        let mut hung: HashMap<(u32, usize), u32> = HashMap::new();
        for (panel, piece) in panels.iter().zip(&mut self.pieces) {
            let mut corners: HashMap<(u32, usize), u32> = HashMap::new();
            let low = |i: u32, points: &[Point]| {
                let spot = &points[piece.corners[i as usize].0 as usize].spot;
                (spot.p.y - edge).abs() < 1.0
            };
            let on: Vec<_> = piece
                .open
                .iter()
                .copied()
                .filter(|e| e.iter().all(|&i| low(i, &self.points)))
                .collect();
            for e in on {
                let mut above = e;
                for row in 1..=rows {
                    let below = (edge - end) * row as f32 / rows as f32;
                    let next = e.map(|i| {
                        *corners.entry((i, row)).or_insert_with(|| {
                            let (from, _) = piece.corners[i as usize];
                            let point = *hung.entry((from, row)).or_insert_with(|| {
                                let mut p = self.points[from as usize].clone();
                                p.spot.p.y -= below;
                                p.spot.leg.t += below / 436.0;
                                p.below = below;
                                self.points.push(p);
                                places.push(places[from as usize] - Vec3::Y * below);
                                self.points.len() as u32 - 1
                            });
                            let uv = (panel.uv)(&self.points[point as usize].spot);
                            piece.corners.push((point, uv));
                            piece.corners.len() as u32 - 1
                        })
                    });
                    // The cloth lies to the left of an open edge.
                    piece.tris.push([above[1], above[0], next[0]]);
                    piece.tris.push([above[1], next[0], next[1]]);
                    above = next;
                }
            }
        }
    }

    /// Triangles go to the submesh of the body part they cover.
    fn sort_parts(&mut self, piece: Piece, garment: &Garment) {
        let part = |t: &[u32; 3]| {
            let spots = t.map(|i| self.points[piece.corners[i as usize].0 as usize].spot);
            garment.part(
                piece.part,
                spots[0].p.y.max(spots[1].p.y).max(spots[2].p.y),
                spots[0].right,
            )
        };
        let mut parts: Vec<_> = piece.tris.iter().map(part).collect();
        let owner: HashMap<_, _> = piece
            .tris
            .iter()
            .zip(&parts)
            .flat_map(|(t, &part)| (0..3).map(move |k| ([t[k], t[(k + 1) % 3]], part)))
            .collect();
        let of = piece.tris.iter().zip(parts.clone()).collect::<Vec<_>>();
        parts.sort_unstable_by_key(|p| *p as u32);
        parts.dedup();
        for part in parts {
            let mut moved: HashMap<u32, u32> = HashMap::new();
            let mut corners = Vec::new();
            let mut place = |i: u32| {
                *moved.entry(i).or_insert_with(|| {
                    corners.push(piece.corners[i as usize]);
                    corners.len() as u32 - 1
                })
            };
            let mine = of.iter().filter(|(_, p)| *p == part);
            let tris = mine.map(|(t, _)| t.map(&mut place)).collect();
            let edges = piece.open.iter().filter(|e| owner[*e] == part);
            let open = edges.map(|e| e.map(&mut place)).collect();
            self.pieces.push(Piece {
                part,
                corners,
                tris,
                open,
            });
        }
    }

    fn panel(
        body: &SculptedSubmesh,
        measure: &Measure,
        sheet: &[Spot],
        panel: &Panel,
    ) -> super::super::super::underwear::Panel {
        let near = |s: &Spot| (panel.inside)(s).into_iter().all(|d| d > -34.0);
        let near: Vec<_> = sheet.iter().map(near).collect();
        cut_cloth::<2, 3>(
            body,
            |tri| tri.iter().all(|&i| !near[i as usize]),
            |p| (panel.inside)(&measure.spot(p)),
        )
    }

    // Finds the seams, the open edges and the neighbours of every point.
    fn join(&mut self) {
        self.start.clear();
        self.links.clear();
        let mut edges: HashMap<[u32; 2], u32> = HashMap::new();
        for piece in &self.pieces {
            for t in &piece.tris {
                let ids = t.map(|i| piece.corners[i as usize].0);
                for k in 0..3 {
                    let (a, b) = (ids[k], ids[(k + 1) % 3]);
                    *edges.entry([a.min(b), a.max(b)]).or_default() += 1;
                }
            }
        }
        let mut sorted: Vec<_> = edges.iter().map(|(&e, &n)| (e, n)).collect();
        sorted.sort_unstable();
        let mut near = vec![Vec::new(); self.points.len()];
        let mut along = vec![Vec::new(); self.points.len()];
        for &([a, b], n) in &sorted {
            near[a as usize].push(b);
            near[b as usize].push(a);
            if n == 1 {
                along[a as usize].push(b);
                along[b as usize].push(a);
            }
        }
        for (p, along) in self.points.iter_mut().zip(&along) {
            p.rim = match along[..] {
                [a, b, ..] => Some([a, b]),
                _ => None,
            };
        }
        for piece in &mut self.pieces {
            piece.open.clear();
            for t in &piece.tris {
                for k in 0..3 {
                    let e = [t[k], t[(k + 1) % 3]];
                    let [a, b] = e.map(|i| piece.corners[i as usize].0);
                    if edges[&[a.min(b), a.max(b)]] == 1 {
                        piece.open.push(e);
                    }
                }
            }
        }
        self.start.push(0);
        for list in near {
            self.links.extend(list);
            self.start.push(self.links.len() as u32);
        }
    }

    fn measure_hems(&mut self, places: &[Vec3]) {
        let mut queue = BinaryHeap::new();
        for (i, p) in self.points.iter_mut().enumerate() {
            if p.rim.is_some() {
                p.hem = 0.0;
                queue.push(Reverse((0u32, i as u32)));
            }
        }
        while let Some(Reverse((far, i))) = queue.pop() {
            if far as f32 * 1e-3 > self.points[i as usize].hem + 1e-3 {
                continue;
            }
            for k in self.start[i as usize]..self.start[i as usize + 1] {
                let j = self.links[k as usize];
                let next =
                    self.points[i as usize].hem + places[i as usize].distance(places[j as usize]);
                if next < self.points[j as usize].hem {
                    self.points[j as usize].hem = next;
                    queue.push(Reverse(((next * 1e3) as u32, j)));
                }
            }
        }
    }

    pub fn neighbours(&self, i: usize) -> &[u32] {
        &self.links[self.start[i] as usize..self.start[i + 1] as usize]
    }

    /// Open edges as closed loops of points, in the order of their triangles.
    pub fn loops(&self) -> Vec<Vec<u32>> {
        let mut next = HashMap::new();
        for piece in &self.pieces {
            for e in &piece.open {
                let [a, b] = e.map(|i| piece.corners[i as usize].0);
                next.insert(a, b);
            }
        }
        let mut starts: Vec<_> = next.keys().copied().collect();
        starts.sort_unstable();
        let mut out = Vec::new();
        for from in starts {
            let mut path = Vec::new();
            let mut at = from;
            while let Some(to) = next.remove(&at) {
                path.push(at);
                at = to;
            }
            if path.len() > 4 {
                out.push(path);
            }
        }
        out
    }
}

/// A garment that is cut and waits for a pose.
#[derive(Debug)]
pub(super) struct Ready {
    pub garment: Garment,
    pub cut: Cut,
    pub trimmings: Trimmings,
}

/// Everything that is prepared once for a body and a choice of garments.
#[derive(Debug)]
pub(super) struct Rack {
    pub measure: Measure,
    pub sheet: Arc<Vec<Spot>>,
    /// Edges between the control vertices of the skin.
    pub edges: Arc<Vec<[u32; 2]>>,
    pub garments: Vec<Arc<Ready>>,
    /// Faces of the control mesh that nobody sees below the clothes.
    pub covered: Arc<Vec<bool>>,
    pub limbs: Limbs,
}

type Measured = (Measure, Arc<Vec<Spot>>, Arc<Vec<[u32; 2]>>);

/// Every edge of the control mesh once.
fn edges(body: &SculptedSubmesh) -> Vec<[u32; 2]> {
    let mut all: Vec<_> = body
        .quads
        .iter()
        .flat_map(|q| (0..4).map(|k| (q[k], q[(k + 1) % 4])))
        .filter(|(a, b)| a != b)
        .map(|(a, b)| [a.min(b), a.max(b)])
        .collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// Cut garments of one mannequin.
#[derive(Clone, Debug, Default)]
pub(in crate::blender_asset) struct Hangers {
    measured: std::sync::OnceLock<Option<Measured>>,
    racks: Shelf<u32, Rack, 6>,
}

impl Hangers {
    pub(super) fn rack(
        &self,
        asset: &SculptedCharacterAsset,
        body: &SculptedSubmesh,
        params: &CausalDeformParams,
    ) -> Option<Arc<Rack>> {
        let closet = params.closet()?;
        let limbs = params.limb_presence.iter().map(|l| f32::from(*l as u8));
        let key = limbs.fold(closet.pattern_key(), super::fnv1a_f32);
        if let Some(rack) = self.racks.find(&key) {
            return Some(rack);
        }
        let (measure, sheet, edges) = self
            .measured
            .get_or_init(|| {
                let measure = Measure::take(asset, body)?;
                let sheet = Arc::new(measure.sheet(body));
                Some((measure, sheet, Arc::new(edges(body))))
            })
            .clone()?;
        let worn = Garment::worn(closet);
        let limbs = Limbs::of(asset, params, &sheet);
        let under = |s: &Spot| {
            let below = shoes::hides(closet.shoes, s) || worn.iter().any(|g| g.hides(s));
            below && limbs.left(s) > 45.0
        };
        let under: Vec<_> = sheet.iter().map(under).collect();
        let covered = |q: &[u32; 4]| q.iter().all(|&i| under[i as usize]);
        let covered = Arc::new(body.quads.iter().map(covered).collect());
        // A slider changes one garment, the others are ready.
        let ready = |garment: &Garment| {
            self.racks.ask(|rack| {
                let mut ready = rack.garments.iter().filter(|_| rack.limbs == limbs);
                ready.find(|ready| ready.garment == *garment).cloned()
            })
        };
        let sew = |garment: Garment| {
            let cut = Cut::new(body, &measure, &sheet, limbs, &garment);
            Arc::new(Ready {
                trimmings: Trimmings::new(&garment, &cut),
                garment,
                cut,
            })
        };
        let garments = std::thread::scope(|s| {
            let sew = &sew;
            let work: Vec<_> = worn
                .into_iter()
                .map(|garment| ready(&garment).ok_or_else(|| s.spawn(move || sew(garment))))
                .collect();
            let done = work.into_iter();
            done.map(|work| work.unwrap_or_else(joined)).collect()
        });
        let rack = Rack {
            measure,
            sheet,
            edges,
            garments,
            covered,
            limbs,
        };
        Some(self.racks.keep(key, rack))
    }
}
