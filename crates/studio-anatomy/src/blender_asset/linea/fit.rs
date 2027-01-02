use super::super::{
    astra, smoothstep01, CausalDeformParams, EvaluatedSculptedSubmesh as Mesh,
    EvaluatedVertex as Vertex, SubmeshLayer, Vec2, Vec3,
};
use super::{
    pack::{short, Cut},
    Print, Slot,
};
use studio_math::Mat3;

pub(in crate::blender_asset) struct Dress {
    pub clothes: Vec<Mesh>,
    pub patch: Option<Mesh>,
    pub hidden: Vec<bool>,
}

fn packed(b: &[u8], scale: f32) -> Vec3 {
    let get = |i| i16::from_le_bytes([b[i], b[i + 1]]) as f32 * scale;
    Vec3::new(get(0), get(2), get(4))
}

struct Anchor {
    origin: Vec3,
    centre: Vec3,
    frame: Mat3,
}
impl Anchor {
    fn pose(&self, rest: Vec3) -> Vec3 {
        self.centre + self.frame * (rest - self.origin)
    }
}

fn anchors(model: &astra::Fitting) -> Vec<Anchor> {
    model
        .skin
        .vertices
        .iter()
        .zip(model.posed)
        .map(|(skin, v)| {
            let mut frame = Mat3::ZERO;
            for (&j, &w) in skin.joints.iter().zip(&skin.weights) {
                if w > 0. {
                    frame += Mat3::from_mat4(model.mats[j as usize]) * w;
                }
            }
            Anchor {
                origin: skin.pos,
                centre: v.pos,
                frame,
            }
        })
        .collect()
}

fn surface(v: &[u8], rest: Vec3, source: &[Anchor]) -> Vec3 {
    let mut sum = Vec3::ZERO;
    let mut total = 0.;
    for i in 0..4 {
        let w = f32::from(v[14 + i]);
        if w > 0. {
            sum += source[short(&v[6 + 2 * i..])].pose(rest) * w;
            total += w;
        }
    }
    sum / total
}

fn shade(mesh: &mut Mesh) {
    for t in mesh.indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[t[i] as usize].pos);
        let normal = (b - a).cross(c - a);
        for &i in t {
            mesh.vertices[i as usize].normal += normal;
        }
    }
    for v in &mut mesh.vertices {
        v.normal = v.normal.normalize_or(Vec3::Y);
    }
}

fn cover(hidden: &mut [bool], cut: &Cut) {
    for (i, v) in hidden.iter_mut().enumerate() {
        *v |= cut.hidden[i / 8] & (1 << (i % 8)) != 0;
    }
}

impl Print {
    fn sample(&self, uv: Vec2, color: Vec3) -> Vec3 {
        let texel = |x: f32| ((x.clamp(0., 1.) * (Self::SIDE - 1) as f32).round()) as usize;
        let [r, g, b, a] = self.pixels[texel(1. - uv.y) * Self::SIDE + texel(uv.x)];
        color.lerp(
            (Vec3::new(r.into(), g.into(), b.into()) / 255.).powf(2.2),
            f32::from(a) / 255.,
        )
    }
}

/// The pinch follows the actual curled hand after IK. Move a continuous
/// patch of the front hem; the thread meshes inherit the same displacement.
fn pinch(model: &astra::Fitting, mesh: &mut Mesh, anchors: &mut [Anchor], pull: f32) {
    use super::super::atelier::Digit;
    let tip = |d: Digit| {
        let i = model
            .asset
            .bones
            .iter()
            .position(|b| b.name == d.tip(false))?;
        Some(model.mats[i].transform_point3(model.asset.bones[i].tail_rest))
    };
    let (Some(thumb), Some(index)) = (tip(Digit::Thumb), tip(Digit::Index)) else {
        return;
    };
    let target = thumb.lerp(index, 0.5);
    let score = |a: &Anchor| a.origin.y + 0.95 * (a.origin.x - 0.113).abs();
    let Some(point) = anchors
        .iter()
        .filter(|a| a.origin.z > 0.04)
        .min_by(|a, b| score(a).total_cmp(&score(b)))
    else {
        return;
    };
    let centre = point.origin;
    let move_by = (target - point.centre) * smoothstep01((pull - 0.16) / 0.16);
    for (a, v) in anchors.iter_mut().zip(&mut mesh.vertices) {
        let d = (a.origin - centre) / Vec3::new(0.144, 0.216, 0.102);
        let falloff = (-d.length_squared()).exp() * smoothstep01(a.origin.z / 0.04);
        a.centre += move_by * falloff;
        v.pos = a.centre;
    }
}

/// Fair the *motion*, leaving the folds of the Blender pattern at rest intact.
fn relax(mesh: &mut Mesh, anchors: &mut [Anchor]) {
    let mut offsets = vec![Vec3::ZERO; anchors.len()];
    let mut counts = vec![0_u32; anchors.len()];
    for pass in 0..4 {
        offsets.fill(Vec3::ZERO);
        for t in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| t[i] as usize);
            for (i, j) in [(a, b), (b, c), (c, a)] {
                offsets[i] += anchors[j].centre - anchors[j].origin;
                offsets[j] += anchors[i].centre - anchors[i].origin;
                if pass == 0 {
                    counts[i] += 1;
                    counts[j] += 1;
                }
            }
        }
        for (i, a) in anchors.iter_mut().enumerate() {
            if counts[i] > 0 {
                a.centre = a
                    .centre
                    .lerp(a.origin + offsets[i] / counts[i] as f32, 0.48);
                mesh.vertices[i].pos = a.centre;
            }
        }
    }
}

fn garment(
    model: &astra::Fitting,
    p: &CausalDeformParams,
    slot: Slot,
    body: &[Anchor],
    dress: &mut Dress,
) {
    let fit = &p.linea;
    let id = fit.look.item(slot);
    if id == 0 {
        return;
    }
    let library = model.asset.library.as_ref().expect("loaded studio");
    let cut = &library.clothes[usize::from(id) - 1];
    let upper = if slot == Slot::Underwear && cut.parts.len() == 4 && fit.look.underwear_top() != id
    {
        Some(&library.clothes[usize::from(fit.look.underwear_top()) - 1])
    } else {
        None
    };
    if let Some(bra) = upper {
        for (i, q) in model.skin.quads.iter().enumerate() {
            let which =
                if model.skin.vertices[q[0] as usize].pos.y > model.asset.landmarks.hips_y + 0.16 {
                    bra
                } else {
                    cut
                };
            dress.hidden[i] |= which.hidden[i / 8] & (1 << (i % 8)) != 0;
        }
    } else if slot == Slot::Shorts {
        // Do not remove the ring of skin that becomes visible inside the cuff
        // when a bent knee is higher than the waist.
        let mut open = vec![false; model.skin.weld_group_count as usize];
        for (i, q) in model.skin.quads.iter().enumerate() {
            if cut.hidden[i / 8] & (1 << (i % 8)) == 0 {
                for &v in q {
                    open[model.skin.seam_weld_groups[v as usize] as usize] = true;
                }
            }
        }
        for (i, q) in model.skin.quads.iter().enumerate() {
            if q.iter()
                .all(|&v| !open[model.skin.seam_weld_groups[v as usize] as usize])
            {
                dress.hidden[i] = true;
            }
        }
    } else {
        cover(&mut dress.hidden, cut);
    }
    // Avoid drawing layers completely enclosed by an opaque garment.
    let has = |part| fit.look.item(part) != 0;
    let under = slot == Slot::Underwear;
    let scale = model.scale * 1000.;
    let hips = model.asset.landmarks.hips_y;
    let mut sources = vec![Vec::new()];
    for part_index in 0..cut.parts.len() {
        let (id, cut) = match upper {
            Some(bra) if part_index >= 2 => (fit.look.underwear_top(), bra),
            _ => (id, cut),
        };
        let part = &cut.parts[part_index];
        let data = &library.cloth[part.bytes.clone()];
        let source = if part.source == 0 {
            body
        } else {
            &sources[part.source]
        };
        let mut mesh = Mesh {
            name: format!(
                "LINEA {id:02} {} / {}",
                super::NAMES[usize::from(id)],
                part_index + 1
            ),
            layer: SubmeshLayer::L3OutfitAthletic,
            material_id: 19,
            vertices: Vec::with_capacity(data.len() / 23),
            indices: part.indices.clone(),
        };
        let mut bindings = Vec::new();
        let carrier = cut.parts.iter().any(|next| next.source == part_index + 1);
        if carrier {
            bindings.reserve(data.len() / 23);
        }
        for v in data.chunks_exact(23) {
            let rest = packed(v, 1. / 16384.);
            let mut pos = surface(v, rest, source);
            if part.source == 0 && slot == Slot::Top {
                let hem = smoothstep01((hips + 0.40 - rest.y) / 0.37);
                let trunk = smoothstep01((0.31 - rest.x.abs()) / 0.15);
                let side = Vec3::new(rest.x, 0., rest.z).normalize_or_zero();
                let pinch = Vec2::new((rest.x - 0.114) / 0.117, (rest.y - hips + 0.01) / 0.17);
                let pull =
                    ((-pinch.length_squared()).exp() * smoothstep01(rest.z / 0.052)) * p.pull();
                pos += scale
                    * (fit.cloth * hem * trunk
                        + Vec3::new(0.018, 0.043, 0.127) * pull
                        + side * hem * trunk * 0.002);
            }
            if carrier {
                let mut frame = Mat3::ZERO;
                let mut sum = 0.;
                for i in 0..4 {
                    let w = f32::from(v[i + 14]);
                    frame += source[short(&v[6 + i * 2..])].frame * w;
                    sum += w;
                }
                bindings.push(Anchor {
                    origin: rest,
                    centre: pos,
                    frame: frame * (1. / sum),
                });
            }
            let uv = Vec2::new(short(&v[18..]) as f32, short(&v[20..]) as f32) / 65535.;
            let mut base = part.palette[v[22] as usize];
            if let Some(tint) = fit.look.tint[slot as usize] {
                if v[22] < 3 || (22..=30).contains(&id) {
                    base = Vec3::from_array(tint);
                }
            }
            if part.panel {
                if let Some(image) = &fit.prints[slot as usize] {
                    base = image.sample(uv, base);
                }
            }
            mesh.vertices.push(Vertex {
                pos,
                normal: Vec3::ZERO,
                uv,
                color: base.extend(1.).to_array(),
                layer_id: 4.,
                material_id: 19,
                face_mask: if v[22] == 5 { 0.82 } else { 0. },
                tension: 0.,
                part_id: if slot == Slot::Top { 270 } else { 20 },
            });
        }
        if carrier && part_index == 0 && matches!(slot, Slot::Top | Slot::Shorts) {
            relax(&mut mesh, &mut bindings);
            if slot == Slot::Top && p.pull() > 0. {
                pinch(model, &mut mesh, &mut bindings, p.pull());
            }
        }
        sources.push(bindings);
        if under
            && (if part_index >= 2 {
                has(Slot::Top)
            } else {
                has(Slot::Shorts) || has(Slot::Tights)
            })
        {
            continue;
        }
        shade(&mut mesh);
        dress.clothes.push(mesh);
    }
}

fn patch(
    model: &astra::Fitting,
    p: &CausalDeformParams,
    body: &[Anchor],
    dress: &mut Dress,
) -> Mesh {
    let library = model.asset.library.as_ref().expect("loaded studio");
    let cut = &library.anatomy;
    cover(&mut dress.hidden, cut);
    let data = &cut.parts[0];
    let flex = p
        .action
        .thigh
        .map(|angle| ((angle.to_radians() - 0.095) * 1.53).clamp(0., 1.));
    let pose = model.asset.torso_pose(p);
    let hips = p.action.turn().inverse() * pose.hips_rot;
    let vertices = library.atlas[data.bytes.clone()]
        .chunks_exact(34)
        .map(|v| {
            let rest = packed(v, 1. / 16384.);
            let at = &body[short(&v[6..])];
            let mut pos = if v[14] == 255 && at.origin.distance_squared(rest) < 1.0e-8 {
                at.centre
            } else {
                surface(v, rest, body)
            };
            let mut offset =
                packed(&v[22..], 1.0e-6) * flex[0] + packed(&v[28..], 1.0e-6) * flex[1];
            for i in 0..4 {
                offset += p.linea.offsets[i] * (f32::from(v[18 + i]) / 255.);
            }
            pos += hips * offset;
            Vertex {
                pos,
                normal: Vec3::ZERO,
                uv: Vec2::ZERO,
                color: p.skin_color_linear,
                layer_id: 2.,
                material_id: 7,
                face_mask: 0.,
                tension: 0.,
                part_id: 1,
            }
        })
        .collect();
    let mut mesh = Mesh {
        name: "ATLAS 04".into(),
        layer: SubmeshLayer::L3Body,
        material_id: 7,
        vertices,
        indices: data.indices.clone(),
    };
    shade(&mut mesh);
    for (v, out) in library.atlas[data.bytes.clone()]
        .chunks_exact(34)
        .zip(&mut mesh.vertices)
    {
        let i = short(&v[6..]);
        let skin = model.posed[i];
        if v[14] == 255 && out.pos.distance_squared(skin.pos) < 1.0e-8 {
            out.normal = skin.normal;
            out.color = skin.color;
            out.uv = skin.uv;
        }
    }
    mesh
}

pub(in crate::blender_asset) fn dress(
    model: &astra::Fitting,
    p: &CausalDeformParams,
    visible: bool,
) -> Option<Dress> {
    let linea = p.outfit_style == CausalDeformParams::LINEA;
    let atlas = visible && p.atlas_visible();
    if !atlas && !linea {
        return None;
    }
    model.asset.library.as_ref()?;
    let body = anchors(model);
    let mut dress = Dress {
        clothes: Vec::new(),
        patch: None,
        hidden: vec![false; model.skin.quads.len()],
    };
    if linea {
        for slot in Slot::ALL {
            garment(model, p, slot, &body, &mut dress);
        }
    }
    if atlas {
        dress.patch = Some(patch(model, p, &body, &mut dress));
    }
    Some(dress)
}
