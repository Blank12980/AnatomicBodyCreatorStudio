//! Colours of a figure as pictures. MToon, the material of VRM, ignores
//! vertex colours, so everything they hold is painted into textures.
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use std::collections::HashMap;
use studio_anatomy::blender_asset::couture::Atlas;
use studio_anatomy::blender_asset::figure::{Figure, FigureMesh, Finish};
use studio_math::{color, Vec2, Vec3, Vec4};

/// What a surface is made of. Each kind gets one material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Stuff {
    Skin,
    /// Skin that an outline would pull out from under a drawing.
    Fold,
    Cloth,
    /// The inside of clothes, which no light reaches.
    Lining,
    Hair,
    Eye(u8),
    /// Shade over the eyes.
    Veil,
    Ink,
    /// Finishes of the wardrobe, from cloth to lacquer.
    Dyed(u8),
}

/// The part of one mesh that one material covers.
pub(super) struct Piece {
    /// Number of the mesh in the figure.
    pub source: usize,
    pub stuff: Stuff,
    /// Vertices of that mesh, and their places in the picture.
    pub points: Vec<(u32, Vec2)>,
    pub indices: Vec<u32>,
}

pub(super) struct Baked {
    pub pieces: Vec<Piece>,
    pub skin: Option<RgbImage>,
    pub cloth: Option<Cloth>,
    pub hair: Option<RgbImage>,
    /// Flat colours and short blends of three colours.
    pub palette: Option<RgbaImage>,
}

pub(super) struct Cloth {
    pub color: RgbImage,
    /// Colour of the polished parts, black elsewhere.
    pub shine: RgbImage,
}

const SKIN_SIZE: u32 = 2048;
/// Shades of single locks that the picture of the hair keeps apart.
const SHADES: usize = 4;
/// Alpha below which cloth faces the inside of a garment.
const INSIDE: f32 = 0.80;

fn encode(c: f32) -> u8 {
    (color::encode(c.clamp(0.0, 1.0)) * 255.0).round() as u8
}

fn decode(c: u8) -> f32 {
    color::decode(f32::from(c) / 255.0)
}

fn ink(color: [f32; 4]) -> [u8; 4] {
    let [r, g, b, a] = color;
    [
        encode(r),
        encode(g),
        encode(b),
        (a.clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

/// Colour and polish that the atlas shows at a point.
fn sample(atlas: &Atlas, uv: Vec2) -> [u8; 4] {
    let last = atlas.size.saturating_sub(1);
    let [x, y] = uv
        .to_array()
        .map(|k| ((k * atlas.size as f32).max(0.0) as u32).min(last));
    let i = 4 * (y as usize * atlas.size as usize + x as usize);
    std::array::from_fn(|k| atlas.rgba8[i + k])
}

/// Collects the corners of the triangles of one material.
struct Gather<K> {
    piece: Piece,
    known: HashMap<(u32, K), u32>,
}

impl<K: std::hash::Hash + Eq> Gather<K> {
    fn new(source: usize, stuff: Stuff) -> Self {
        Self {
            piece: Piece {
                source,
                stuff,
                points: Vec::new(),
                indices: Vec::new(),
            },
            known: HashMap::new(),
        }
    }

    /// Points of the same vertex with the same `key` are one.
    fn add(&mut self, vertex: u32, key: K, uv: Vec2) {
        let points = &mut self.piece.points;
        let id = *self.known.entry((vertex, key)).or_insert_with(|| {
            points.push((vertex, uv));
            points.len() as u32 - 1
        });
        self.piece.indices.push(id);
    }
}

/// Number of a block of the palette and of a corner in it.
type Spot = (usize, u8);

/// A picture of small blocks. Three corners of a block blend three colours
/// the way vertex colours do.
#[derive(Default)]
struct Palette {
    known: HashMap<[[u8; 4]; 3], usize>,
    blocks: Vec<[[u8; 4]; 4]>,
}

impl Palette {
    /// Number of the block for the corners of a triangle.
    fn block(&mut self, corners: [[f32; 4]; 3]) -> usize {
        let key = corners.map(ink);
        *self.known.entry(key).or_insert_with(|| {
            let [a, b, c] = corners.map(Vec4::from);
            let [a8, b8, c8] = key;
            self.blocks.push([a8, b8, c8, ink((b + c - a).to_array())]);
            self.blocks.len() - 1
        })
    }

    /// Pixels along the picture, a power of two.
    fn size(&self) -> u32 {
        let mut size = 32u32;
        while ((size / 2) * (size / 2)) < self.blocks.len() as u32 {
            size *= 2;
        }
        size
    }

    /// Places of the three corners of a block. A block of one colour is met
    /// in its middle.
    fn places(&self, block: usize, size: u32) -> [Vec2; 3] {
        let row = (size / 2) as usize;
        let origin = Vec2::new((block % row) as f32, (block / row) as f32) * 2.0;
        let [a, b, c, _] = self.blocks[block];
        let corners = if a == b && b == c {
            [Vec2::ONE; 3]
        } else {
            [
                Vec2::new(0.5, 0.5),
                Vec2::new(1.5, 0.5),
                Vec2::new(0.5, 1.5),
            ]
        };
        corners.map(|p| (origin + p) / size as f32)
    }

    fn picture(&self) -> Option<RgbaImage> {
        let size = self.size();
        let mut out = RgbaImage::new(size, size);
        for (i, block) in self.blocks.iter().enumerate() {
            let i = i as u32;
            let (x, y) = (i % (size / 2) * 2, i / (size / 2) * 2);
            for (k, ink) in (0..).zip(block) {
                out.put_pixel(x + k % 2, y + k / 2, Rgba(*ink));
            }
        }
        (!self.blocks.is_empty()).then_some(out)
    }
}

/// Colour of the skin over its own coordinates.
fn skin(figure: &Figure) -> Option<RgbImage> {
    let size = SKIN_SIZE as usize;
    let on_body = |m: &&FigureMesh| m.finish.is_skin() && !m.name.starts_with("Drawn");
    let body = || figure.meshes.iter().filter(on_body);
    let (sum, count) = body()
        .flat_map(|m| &m.vertices)
        .fold((Vec4::ZERO, 0.0f32), |(sum, n), v| {
            (sum + Vec4::from(v.color), n + 1.0)
        });
    if count == 0.0 {
        return None;
    }
    let mut color = vec![(sum / count).truncate(); size * size];
    let mut covered = vec![false; size * size];
    for m in body() {
        for t in m.indices.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| &m.vertices[t[k] as usize]);
            let p = v.map(|v| v.uv * size as f32);
            let area = (p[1] - p[0]).perp_dot(p[2] - p[0]);
            if area.abs() < 1e-9 {
                continue;
            }
            let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
            let range = |lo: f32, hi: f32| {
                let edge = |k: f32| (k.max(0.0) as usize).min(size);
                edge(lo.floor())..edge(hi.ceil())
            };
            // Half a pixel more closes the gaps along shared edges.
            let slack = -0.5 * (hi - lo).max_element() / area.abs();
            for y in range(lo.y, hi.y) {
                for x in range(lo.x, hi.x) {
                    let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let b = (q - p[0]).perp_dot(p[2] - p[0]) / area;
                    let c = (p[1] - p[0]).perp_dot(q - p[0]) / area;
                    if b < slack || c < slack || 1.0 - b - c < slack {
                        continue;
                    }
                    let mixed = Vec4::from(v[0].color) * (1.0 - b - c)
                        + Vec4::from(v[1].color) * b
                        + Vec4::from(v[2].color) * c;
                    color[y * size + x] = mixed.truncate();
                    covered[y * size + x] = true;
                }
            }
        }
    }
    spread(&mut color, &mut covered, size);
    let tint = |x: u32, y: u32| {
        figure.face.as_ref().map_or(Vec3::ONE, |face| {
            let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / SKIN_SIZE as f32;
            let [r, g, b, _] = sample(face, at);
            Vec3::new(decode(r), decode(g), decode(b))
        })
    };
    Some(RgbImage::from_fn(SKIN_SIZE, SKIN_SIZE, |x, y| {
        let c = color[y as usize * size + x as usize] * tint(x, y);
        Rgb(c.to_array().map(encode))
    }))
}

/// Continues the colour past the edges of the islands, for coarse mip levels.
fn spread(color: &mut [Vec3], covered: &mut [bool], size: usize) {
    const REACH: usize = 12;
    let mut rim: Vec<usize> = (0..color.len()).filter(|&i| covered[i]).collect();
    for _ in 0..REACH {
        let mut next = Vec::new();
        for i in rim {
            let (x, y) = (i % size, i / size);
            let near = [
                (x > 0).then(|| i - 1),
                (x + 1 < size).then_some(i + 1),
                (y > 0).then(|| i - size),
                (y + 1 < size).then_some(i + size),
            ];
            for j in near.into_iter().flatten() {
                if !covered[j] {
                    covered[j] = true;
                    color[j] = color[i];
                    next.push(j);
                }
            }
        }
        rim = next;
    }
}

/// The part of the atlas that the hair shows, once for every shade of a lock.
struct Mane {
    origin: Vec2,
    extent: Vec2,
    size: Vec2,
    lightest: f32,
    step: f32,
    atlas: f32,
}

impl Mane {
    const COLUMNS: usize = 2;

    fn new(figure: &Figure, atlas: &Atlas) -> Option<Self> {
        let hair = figure.meshes.iter().filter(|m| is_hair(m));
        let mut points = hair.flat_map(|m| &m.vertices).peekable();
        points.peek()?;
        let start = (Vec2::MAX, Vec2::MIN, f32::MAX, f32::MIN);
        let (lo, hi, dark, light) = points.fold(start, |(lo, hi, dark, light), v| {
            let shade = v.color[0];
            (
                lo.min(v.uv),
                hi.max(v.uv),
                dark.min(shade),
                light.max(shade),
            )
        });
        let size = atlas.size as f32;
        let origin = (lo * size - 3.0).floor().max(Vec2::ZERO);
        let extent = (hi * size + 3.0).ceil().min(Vec2::splat(size)) - origin;
        let rows = SHADES.div_ceil(Self::COLUMNS);
        Some(Self {
            origin,
            extent,
            size: extent * Vec2::new(Self::COLUMNS as f32, rows as f32),
            lightest: light,
            step: (light - dark) / SHADES as f32,
            atlas: size,
        })
    }

    fn shade(&self, tint: f32) -> usize {
        ((self.lightest - tint) / self.step.max(1e-6)).clamp(0.0, SHADES as f32 - 1.0) as usize
    }

    fn corner(&self, shade: usize) -> Vec2 {
        let cell = [shade % Self::COLUMNS, shade / Self::COLUMNS];
        self.extent * Vec2::new(cell[0] as f32, cell[1] as f32)
    }

    fn place(&self, uv: Vec2, shade: usize) -> Vec2 {
        (uv * self.atlas - self.origin + self.corner(shade)) / self.size
    }

    fn picture(&self, atlas: &Atlas) -> RgbImage {
        let tint = |shade: usize| self.lightest - (shade as f32 + 0.5) * self.step;
        let tables = [0, 1, 2, 3].map(|shade| {
            let k = tint(shade);
            (0..=255u8)
                .map(|c| encode(decode(c) * k))
                .collect::<Vec<_>>()
        });
        let [w, h] = self.extent.to_array().map(|k| k as u32);
        RgbImage::from_fn(self.size.x as u32, self.size.y as u32, |x, y| {
            let shade = (y / h) as usize * Self::COLUMNS + (x / w) as usize;
            let at = Vec2::new((x % w) as f32 + 0.5, (y % h) as f32 + 0.5);
            let [r, g, b, _] = sample(atlas, (at + self.origin) / self.atlas);
            let table = &tables[shade.min(SHADES - 1)];
            Rgb([r, g, b].map(|c| table[usize::from(c)]))
        })
    }
}

fn is_hair(m: &FigureMesh) -> bool {
    // Ties and pins are painted like clothes.
    m.finish == Finish::Painted && m.name.contains("Hair_")
}

/// Half of the resolution is enough for the mask of the polished parts.
fn cloth(atlas: &Atlas) -> Cloth {
    let size = atlas.size;
    let texel = |x: u32, y: u32| {
        let i = 4 * (y as usize * size as usize + x as usize);
        [0, 1, 2, 3].map(|k| atlas.rgba8[i + k])
    };
    let color = RgbImage::from_fn(size, size, |x, y| {
        let [r, g, b, _] = texel(x, y);
        Rgb([r, g, b])
    });
    let shine = RgbImage::from_fn(size / 2, size / 2, |x, y| {
        let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| texel(2 * x + i, 2 * y + j));
        Rgb([0, 1, 2].map(|k| {
            let lit = four.map(|t| decode(t[k]) * f32::from(t[3]) / 255.0);
            encode(lit.iter().sum::<f32>() / 4.0)
        }))
    });
    Cloth { color, shine }
}

/// Flat colours of a triangle that lies on one spot of the atlas.
fn dab(atlas: &Atlas, m: &FigureMesh, t: [u32; 3]) -> Option<(Stuff, [f32; 4])> {
    let uv = t.map(|i| m.vertices[i as usize].uv);
    let near = 1.5 / atlas.size as f32;
    if uv[0].distance(uv[1]).max(uv[0].distance(uv[2])) > near {
        return None;
    }
    let [r, g, b, polish] = sample(atlas, uv[0]);
    let finish = if polish > 127 { 2 } else { 0 };
    Some((Stuff::Dyed(finish), [decode(r), decode(g), decode(b), 1.0]))
}

pub(super) fn bake(figure: &Figure) -> Baked {
    let atlas = figure.atlas.as_ref();
    let mane = atlas.and_then(|atlas| Mane::new(figure, atlas));
    let mut palette = Palette::default();
    // Blocks of the palette get their places once their number is known.
    let mut flat: Vec<(Gather<Spot>, Vec<Spot>)> = Vec::new();
    let mut pieces = Vec::new();
    for (source, m) in figure.meshes.iter().enumerate() {
        let mut drawn: Vec<Gather<usize>> = Vec::new();
        let first_flat = flat.len();
        for t in m.indices.chunks_exact(3) {
            let t = [t[0], t[1], t[2]];
            let v = t.map(|i| &m.vertices[i as usize]);
            let spot = atlas
                .filter(|_| m.finish == Finish::Painted)
                .and_then(|atlas| dab(atlas, m, t));
            let colors = spot.map_or(v.map(|v| v.color), |(_, color)| [color; 3]);
            let stuff = match (m.finish, spot) {
                (_, Some((stuff, _))) => stuff,
                (Finish::Skin, _) => Stuff::Skin,
                (Finish::Fold, _) => Stuff::Fold,
                (Finish::Painted, _) if is_hair(m) => Stuff::Hair,
                (Finish::Painted, _) => {
                    let open = v.iter().map(|v| v.color[3]).sum::<f32>() / 3.0;
                    if open < INSIDE {
                        Stuff::Lining
                    } else {
                        Stuff::Cloth
                    }
                }
                (Finish::Eye(side), _) => Stuff::Eye(side),
                (Finish::Veil, _) => Stuff::Veil,
                (Finish::Ink, _) => Stuff::Ink,
                (Finish::Dyed(k), _) => Stuff::Dyed(k.min(4)),
            };
            if matches!(stuff, Stuff::Veil | Stuff::Ink | Stuff::Dyed(_)) {
                let block = palette.block(colors);
                let own = flat[first_flat..]
                    .iter()
                    .position(|(g, _)| g.piece.stuff == stuff);
                let own = own.unwrap_or_else(|| {
                    flat.push((Gather::new(source, stuff), Vec::new()));
                    flat.len() - 1 - first_flat
                });
                let (gather, places) = &mut flat[first_flat + own];
                let even = palette.blocks[block][..3]
                    .iter()
                    .all(|c| *c == palette.blocks[block][0]);
                for (k, i) in (0u8..).zip(t) {
                    let key = (block, if even { 0 } else { k });
                    gather.add(i, key, Vec2::ZERO);
                    if gather.piece.points.len() > places.len() {
                        places.push(key);
                    }
                }
                continue;
            }
            let own = drawn.iter().position(|g| g.piece.stuff == stuff);
            let own = own.unwrap_or_else(|| {
                drawn.push(Gather::new(source, stuff));
                drawn.len() - 1
            });
            let shade = mane.as_ref().filter(|_| stuff == Stuff::Hair);
            let tint = v.iter().map(|v| v.color[0]).sum::<f32>() / 3.0;
            let level = shade.map_or(0, |mane| mane.shade(tint));
            for (i, v) in t.into_iter().zip(v) {
                let at = shade.map_or(v.uv, |mane| mane.place(v.uv, level));
                drawn[own].add(i, level, at);
            }
        }
        pieces.extend(drawn.into_iter().map(|g| g.piece));
    }
    let size = palette.size();
    for (gather, places) in flat {
        let mut piece = gather.piece;
        for (point, (block, corner)) in piece.points.iter_mut().zip(places) {
            point.1 = palette.places(block, size)[usize::from(corner)];
        }
        pieces.push(piece);
    }
    let has = |kinds: &[Stuff]| pieces.iter().any(|p| kinds.contains(&p.stuff));
    let cloth = atlas
        .filter(|_| has(&[Stuff::Cloth, Stuff::Lining]))
        .map(cloth);
    Baked {
        skin: skin(figure),
        cloth,
        hair: mane.zip(atlas).map(|(mane, atlas)| mane.picture(atlas)),
        palette: palette.picture(),
        pieces,
    }
}

/// Reflection of a studio on polished parts and on gloss, by the direction
/// of the surface as the viewer sees it.
pub(super) fn matcap(metal: bool) -> RgbImage {
    const SIZE: u32 = 256;
    let step = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    RgbImage::from_fn(SIZE, SIZE, |x, y| {
        let at = |k: u32| (k as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0;
        let n = Vec2::new(at(x), -at(y));
        let n = n / n.length().max(1.0);
        let slope = n.y * 0.86 + n.x * 0.42;
        let light = if metal {
            let band = step(0.22, 0.36, slope) * (1.0 - step(0.56, 0.74, slope));
            let floor = step(0.55, 0.90, -slope);
            0.62 * band + 0.16 * floor
        } else {
            let spot = (n - Vec2::new(0.24, 0.50)).length();
            0.55 * (1.0 - step(0.10, 0.22, spot)) + 0.10 * step(0.75, 1.0, n.length())
        };
        Rgb([encode(light); 3])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use studio_anatomy::blender_asset::couture::Scheme;
    use studio_anatomy::{CausalDeformParams, SculptedCharacterAsset};
    use studio_schema::MeshDetailLevel;

    fn figure(p: &CausalDeformParams) -> Figure {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/characters/female_canon.abcs");
        let asset = SculptedCharacterAsset::load_from_path(&path).unwrap();
        Figure::build(&asset, p, MeshDetailLevel::Draft)
    }

    /// What a renderer reads at the middle of a triangle.
    fn read(picture: &RgbImage, uv: Vec2) -> [f32; 3] {
        let size = Vec2::new(picture.width() as f32, picture.height() as f32);
        let p = (uv * size - 0.5).max(Vec2::ZERO);
        let (x, y) = (p.x as u32, p.y as u32);
        let near = |i: u32, j: u32| {
            let at = [
                (x + i).min(picture.width() - 1),
                (y + j).min(picture.height() - 1),
            ];
            Vec3::from(picture.get_pixel(at[0], at[1]).0.map(decode))
        };
        let (fx, fy) = (p.x.fract(), p.y.fract());
        let top = near(0, 0).lerp(near(1, 0), fx);
        top.lerp(near(0, 1).lerp(near(1, 1), fx), fy).to_array()
    }

    /// Mean and largest difference between the colours of the figure and of
    /// its pictures, over the middles of all triangles of a kind.
    fn differences(
        figure: &Figure,
        baked: &Baked,
        kind: fn(Stuff) -> bool,
        picture: &RgbImage,
        colour: &dyn Fn([&studio_anatomy::blender_asset::EvaluatedVertex; 3]) -> Vec3,
    ) -> [f32; 2] {
        let (mut sum, mut count, mut most) = (0.0, 0.0f32, 0.0f32);
        for piece in baked.pieces.iter().filter(|p| kind(p.stuff)) {
            for t in piece.indices.chunks_exact(3) {
                let points = [0, 1, 2].map(|k| piece.points[t[k] as usize]);
                let uv = points.iter().map(|p| p.1).sum::<Vec2>() / 3.0;
                let vertices = &figure.meshes[piece.source].vertices;
                let wanted = colour(points.map(|p| &vertices[p.0 as usize]));
                let got = Vec3::from(read(picture, uv));
                let seen = |c: Vec3| Vec3::from(c.to_array().map(encode).map(f32::from));
                let gap = (seen(wanted) - seen(got)).abs().max_element();
                sum += gap;
                count += 1.0;
                most = most.max(gap);
            }
        }
        assert!(count > 100.0);
        [sum / count, most]
    }

    fn mean(v: [&studio_anatomy::blender_asset::EvaluatedVertex; 3]) -> Vec3 {
        v.iter()
            .map(|v| Vec4::from(v.color).truncate())
            .sum::<Vec3>()
            / 3.0
    }

    #[test]
    fn pictures_carry_the_colours_of_the_vertices() {
        let mut p = CausalDeformParams::astra();
        // The drawing of a face lies over the colours of its skin.
        let drawn = figure(&p);
        let face = drawn.face.as_ref().unwrap();
        let baked = bake(&drawn);
        let skin = baked.skin.as_ref().unwrap();
        let colour = |v: [&studio_anatomy::blender_asset::EvaluatedVertex; 3]| {
            let uv = v.iter().map(|v| v.uv).sum::<Vec2>() / 3.0;
            let [r, g, b, _] = sample(face, uv);
            Vec3::new(decode(r), decode(g), decode(b)) * mean(v)
        };
        let [usual, _] = differences(&drawn, &baked, |s| s == Stuff::Skin, skin, &colour);
        assert!(usual < 0.8, "drawn skin {usual}");

        p.toggle_drawing(true);
        let figure = figure(&p);
        let baked = bake(&figure);
        let skin = baked.skin.as_ref().unwrap();
        let [usual, most] = differences(&figure, &baked, |s| s == Stuff::Skin, skin, &mean);
        assert!(usual < 0.8 && most < 24.0, "skin {usual} {most}");
        let palette = baked.palette.as_ref().unwrap();
        let palette = image::DynamicImage::from(palette.clone()).to_rgb8();
        let flat = |s| matches!(s, Stuff::Dyed(_) | Stuff::Ink);
        let [usual, most] = differences(&figure, &baked, flat, &palette, &mean);
        // The fourth corner of a block cannot be darker than black, which
        // costs the steepest blends of an iris a little.
        assert!(usual < 0.2 && most < 40.0, "palette {usual} {most}");
    }

    #[test]
    fn locks_keep_the_atlas_and_their_own_shade() {
        let figure = figure(&CausalDeformParams::illustrated(Scheme::Peony));
        let atlas = figure.atlas.as_ref().unwrap();
        let baked = bake(&figure);
        let colour = |v: [&studio_anatomy::blender_asset::EvaluatedVertex; 3]| {
            let uv = v.iter().map(|v| v.uv).sum::<Vec2>() / 3.0;
            let [r, g, b, _] = sample(atlas, uv);
            Vec3::new(decode(r), decode(g), decode(b)) * mean(v)
        };
        let hair = baked.hair.as_ref().unwrap();
        let [usual, _] = differences(&figure, &baked, |s| s == Stuff::Hair, hair, &colour);
        assert!(usual < 4.0, "hair {usual}");
    }

    #[test]
    fn every_triangle_gets_exactly_one_place() {
        for p in [
            CausalDeformParams::illustrated(Scheme::Lotus),
            CausalDeformParams::camellia(),
        ] {
            let figure = figure(&p);
            let baked = bake(&figure);
            let mut kinds = std::collections::BTreeSet::new();
            let mut counts = vec![0; figure.meshes.len()];
            for piece in &baked.pieces {
                assert!(
                    kinds.insert((piece.source, piece.stuff)),
                    "a piece is split"
                );
                counts[piece.source] += piece.indices.len();
                assert!(piece
                    .indices
                    .iter()
                    .all(|&i| (i as usize) < piece.points.len()));
                let inside = |uv: Vec2| uv.min_element() >= -1e-4 && uv.max_element() <= 1.0001;
                assert!(
                    piece.points.iter().all(|(_, uv)| inside(*uv)),
                    "{:?}",
                    piece.stuff
                );
            }
            let whole = figure.meshes.iter().map(|m| m.indices.len());
            assert!(whole.eq(counts));
        }
    }

    #[test]
    fn a_block_blends_three_colours_like_the_triangle() {
        let mut palette = Palette::default();
        let corners = [
            [0.9, 0.1, 0.1, 1.0],
            [0.1, 0.8, 0.2, 0.5],
            [0.2, 0.1, 0.7, 0.0],
        ];
        let blended = palette.block(corners);
        let even = palette.block([[0.3, 0.3, 0.3, 1.0]; 3]);
        assert_eq!(palette.block(corners), blended);
        let size = palette.size();
        let picture = palette.picture().unwrap();
        assert_eq!(picture.width(), size);
        for (place, corner) in palette.places(blended, size).into_iter().zip(corners) {
            let at = place * size as f32;
            let texel = picture.get_pixel(at.x as u32, at.y as u32);
            assert_eq!(texel.0, ink(corner));
        }
        let [a, b, c] = palette.places(even, size);
        assert!(a == b && b == c);
        assert!(Palette::default().picture().is_none());
    }
}
