//! Runtime streams are little-endian and bound to a specific ABCS control mesh.
//! Read once in the startup worker. Parts are slices of one shared allocation.
use super::super::{AssetLoadError as Error, Cursor, SculptedCharacterAsset, SubmeshLayer, Vec3};
use std::{fs::File, io::Read, path::Path, sync::Arc};
use studio_schema::CharacterGender;

#[derive(Debug)]
pub(super) struct Part {
    pub source: usize,
    pub panel: bool,
    pub palette: Vec<Vec3>,
    pub bytes: std::ops::Range<usize>,
    pub indices: Vec<u32>,
}

#[derive(Debug)]
pub(super) struct Cut {
    pub parts: Vec<Part>,
    pub hidden: Vec<u8>,
}

#[derive(Debug)]
pub(in crate::blender_asset) struct Library {
    pub(super) clothes: Vec<Cut>,
    pub(super) anatomy: Cut,
    pub(super) cloth: Vec<u8>,
    pub(super) atlas: Vec<u8>,
}

pub(super) fn short(data: &[u8]) -> usize {
    usize::from(u16::from_le_bytes([data[0], data[1]]))
}

fn parse(bytes: &[u8], vertices: usize, faces: usize, atlas: bool) -> Result<Vec<Cut>, Error> {
    let mut c = Cursor::new(bytes);
    let magic = if atlas { b"ATL4" } else { b"LNA1" };
    if c.take(4)? != magic || c.u32()? as usize != vertices || c.u32()? as usize != faces {
        return Err(Error::InvalidHeader);
    }
    let mut cuts = Vec::new();
    for _ in 0..if atlas { 1 } else { 38 } {
        let count = if atlas { 1 } else { c.u8()? };
        if !(1..=8).contains(&count) {
            return Err(Error::InvalidHeader);
        }
        let mut parts = Vec::new();
        let mut sizes = vec![vertices];
        for _ in 0..count {
            let n = c.u32()? as usize;
            let ni = c.u32()? as usize;
            let (source, panel, colors) = if atlas {
                (0, 0, 0)
            } else {
                (c.u8()? as usize, c.u8()?, c.u8()?)
            };
            if !(3..=65535).contains(&n)
                || !(3..=n * 12).contains(&ni)
                || !ni.is_multiple_of(3)
                || source >= sizes.len()
                || colors > 32
                || (!atlas && colors == 0)
                || panel > 1
            {
                return Err(Error::InvalidHeader);
            }
            let mut palette = Vec::new();
            for _ in 0..colors {
                let color = c.vec3()?;
                if !color.is_finite() || color.min_element() < 0. || color.max_element() > 4. {
                    return Err(Error::InvalidHeader);
                }
                palette.push(color);
            }
            let stride = if atlas { 34 } else { 23 };
            let start = c.pos;
            let data = c.take(n * stride)?;
            for v in data.chunks_exact(stride) {
                if (!atlas && v[22] >= colors)
                    || v[14..18].iter().all(|&w| w == 0)
                    || v[6..14].chunks_exact(2).any(|s| short(s) >= sizes[source])
                {
                    return Err(Error::InvalidIndex("LINEA/ATLAS binding".into()));
                }
            }
            let indices: Vec<u32> = c
                .take(ni * 2)?
                .chunks_exact(2)
                .map(|b| short(b) as u32)
                .collect();
            if indices.iter().any(|&i| i as usize >= n) {
                return Err(Error::InvalidIndex("LINEA/ATLAS face".into()));
            }
            parts.push(Part {
                source,
                panel: panel == 1,
                palette,
                bytes: start..start + n * stride,
                indices,
            });
            sizes.push(n);
        }
        cuts.push(Cut {
            parts,
            hidden: c.take(faces.div_ceil(8))?.to_vec(),
        });
    }
    if c.pos != bytes.len() {
        return Err(Error::InvalidHeader);
    }
    Ok(cuts)
}

fn read(path: &Path, max: u64) -> Result<Vec<u8>, Error> {
    let mut data = Vec::new();
    File::open(path)
        .and_then(|f| f.take(max + 1).read_to_end(&mut data))
        .map_err(|source| Error::Io {
            path: path.display().to_string(),
            source,
        })?;
    if data.len() as u64 > max {
        return Err(Error::InvalidHeader);
    }
    Ok(data)
}

impl SculptedCharacterAsset {
    /// Load a distribution mannequin including its native LINEA and ATLAS streams.
    pub fn load_studio(path: &Path) -> Result<Self, Error> {
        let mut asset = Self::load_from_path(path)?;
        let skin = asset
            .submeshes
            .iter()
            .find(|p| p.layer == SubmeshLayer::L3Body && p.material_id == 7)
            .ok_or(Error::InvalidHeader)?;
        let stem = if asset.gender == CharacterGender::Female {
            "female"
        } else {
            "male"
        };
        let cloth = read(&path.with_file_name(format!("{stem}.linea")), 72 << 20)?;
        let atlas = read(&path.with_file_name(format!("{stem}.atlas")), 6 << 20)?;
        let decode =
            |data: &[u8], anatomy| parse(data, skin.vertices.len(), skin.quads.len(), anatomy);
        let clothes = decode(&cloth, false)?;
        // Tops can be borrowed from any other set. Each half needs an
        // independent body binding and a trim bound only to its own panel.
        let sources: &[usize] = if asset.gender == CharacterGender::Female {
            &[0, 1, 0, 3]
        } else {
            &[0, 1]
        };
        for &id in &super::Slot::Underwear.items()[1..] {
            let parts = &clothes[usize::from(id) - 1].parts;
            if parts.iter().map(|p| p.source).ne(sources.iter().copied()) {
                return Err(Error::InvalidIndex("LINEA underwear binding".into()));
            }
        }
        let anatomy = decode(&atlas, true)?.pop().ok_or(Error::InvalidHeader)?;
        asset.library = Some(Arc::new(Library {
            clothes,
            anatomy,
            cloth,
            atlas,
        }));
        Ok(asset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_truncated_stream_bad_bindings_and_foreign_topology() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters/female.atlas");
        let mut bytes = read(&path, 6 << 20).unwrap();
        assert!(parse(&bytes, 14426, 13250, true).is_ok());
        assert!(parse(&bytes[..bytes.len() - 1], 14426, 13250, true).is_err());
        assert!(parse(&bytes, 14454, 13274, true).is_err());
        bytes[26..28].fill(255);
        assert!(parse(&bytes, 14426, 13250, true).is_err());
    }
}
