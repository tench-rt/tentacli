//! Local GoldSrc studio v10 models, engine/studio.h. The consistency
//! bounds are calculated from mesh vertices and bone translations.
//! The movement hull in the file header serves a different purpose.
use anyhow::{Context, Result, ensure};
use binrw::BinRead;
use std::io::Cursor;

#[derive(BinRead)]
#[br(little, magic = b"IDST")]
struct Header {
    version: u32,
    #[br(pad_before = 132)]
    bones: Table,
    #[br(pad_before = 16)]
    sequences: Table,
    #[br(pad_before = 32)]
    parts: Table,
}

#[derive(BinRead)]
#[br(little)]
struct Table {
    count: u32,
    offset: u32,
}

impl Table {
    fn rows<'a>(&self, data: &'a [u8], stride: usize) -> Result<std::slice::ChunksExact<'a, u8>> {
        let size = (self.count as usize)
            .checked_mul(stride)
            .context("Invalid studio count")?;
        let bytes = data
            .get(self.offset as usize..)
            .and_then(|b| b.get(..size))
            .context("Studio table outside file")?;
        Ok(bytes.chunks_exact(stride))
    }
}

// Each run starts with an explicit sample count and a total frame count.
// The last sample repeats for the rest of the run. At integer frame times
// only the extrema of the actual signed 16-bit samples matter.
fn translations(anim: &[u8], axis: usize, mut frames: usize) -> Result<[f32; 2]> {
    let offset = u16::from_le_bytes(anim[2 * axis..2 * axis + 2].try_into()?) as usize;
    if offset == 0 {
        return Ok([0.0; 2]);
    }
    let mut run = anim
        .get(offset..)
        .context("Missing studio translation data")?;
    let mut low = i16::MAX;
    let mut high = i16::MIN;
    while frames > 0 {
        let &[valid, total, ..] = run else {
            anyhow::bail!("Incomplete studio translation run")
        };
        ensure!(
            valid != 0 && valid <= total,
            "Invalid studio translation run"
        );
        let size = 2 + 2 * usize::from(valid);
        for sample in run
            .get(2..size)
            .context("Missing studio samples")?
            .as_chunks::<2>()
            .0
            .iter()
            .take(frames)
        {
            let value = i16::from_le_bytes(*sample);
            low = low.min(value);
            high = high.max(value);
        }
        run = &run[size..];
        frames = frames.saturating_sub(total.into());
    }
    Ok([low.into(), high.into()])
}

// HLDS R_StudioComputeBounds uses the sequence's first animation tracks
// for all bones, combining each bone's own rest position and scale. Add
// the resulting half-extents in both directions for every sequence.
pub fn bounds(data: &[u8]) -> Result<[f32; 6]> {
    let header = Header::read(&mut Cursor::new(data))?;
    ensure!(
        header.version == 10,
        "Unsupported studio version {}",
        header.version
    );
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut include = |axis: usize, value: f32| -> Result<()> {
        ensure!(value.is_finite(), "Invalid studio coordinate");
        min[axis] = min[axis].min(value);
        max[axis] = max[axis].max(value);
        Ok(())
    };
    // Local work limits for supported model files. The on-disk tables
    // use 32-bit file offsets, even in a 64-bit client.
    ensure!(
        header.parts.count <= 64 && header.bones.count <= 256 && header.sequences.count <= 2048,
        "Oversized studio model"
    );
    for part in header.parts.rows(data, 76)? {
        let mut reader = Cursor::new(&part[64..]);
        let count = u32::read_le(&mut reader)?;
        let _base = u32::read_le(&mut reader)?;
        let models = Table {
            count,
            offset: u32::read_le(&mut reader)?,
        };
        ensure!(count <= 128, "Too many submodels");
        for model in models.rows(data, 112)? {
            let mut reader = Cursor::new(&model[80..]);
            let count = u32::read_le(&mut reader)?;
            let _weights = u32::read_le(&mut reader)?;
            let vertices = Table {
                count,
                offset: u32::read_le(&mut reader)?,
            };
            ensure!(count <= 65536, "Too many model vertices");
            for point in vertices.rows(data, 12)? {
                for (axis, coordinate) in point.as_chunks::<4>().0.iter().enumerate() {
                    include(axis, f32::from_le_bytes(*coordinate))?;
                }
            }
        }
    }
    let bones = header.bones.rows(data, 112)?;
    for sequence in header.sequences.rows(data, 176)? {
        let frames = u32::from_le_bytes(sequence[56..60].try_into()?) as usize;
        if frames == 0 || bones.len() == 0 {
            continue;
        }
        ensure!(frames <= 65536, "Oversized studio animation");
        let offset = u32::from_le_bytes(sequence[124..128].try_into()?) as usize;
        let anim = data
            .get(offset..)
            .filter(|a| a.len() >= 12)
            .context("Missing studio animation")?;
        for axis in 0..3 {
            let samples = translations(anim, axis, frames)?;
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for bone in bones.clone() {
                let i = 64 + 4 * axis;
                let base = f32::from_le_bytes(bone[i..i + 4].try_into()?);
                let scale = f32::from_le_bytes(bone[i + 24..i + 28].try_into()?);
                for raw in samples {
                    let value = base + raw * scale;
                    ensure!(value.is_finite(), "Invalid studio translation");
                    lo = lo.min(value);
                    hi = hi.max(value);
                }
            }
            let extent = (hi - lo) * 0.5;
            include(axis, extent)?;
            include(axis, -extent)?;
        }
    }
    ensure!(min.iter().all(|v| v.is_finite()), "No model geometry");
    Ok([min[0], min[1], min[2], max[0], max[1], max[2]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cs16_model_uses_local_mesh_and_rejects_bad_offsets() -> Result<()> {
        // One part, one submodel and two opposite vertices in studio v10.
        let mut data = vec![0u8; 456];
        data[..4].copy_from_slice(b"IDST");
        for (offset, number) in [
            (4, 10u32),
            (204, 1),
            (208, 244),
            (308, 1),
            (316, 320),
            (400, 2),
            (408, 432),
        ] {
            data[offset..offset + 4].copy_from_slice(&number.to_le_bytes());
        }
        let points = [-4f32, 2., 3., 1., -2., 7.];
        for (dest, value) in data[432..].as_chunks_mut::<4>().0.iter_mut().zip(points) {
            dest.copy_from_slice(&value.to_le_bytes());
        }
        assert_eq!(bounds(&data)?, [-4., -2., 3., 1., 2., 7.]);
        assert!(bounds(&data[..450]).is_err());
        data[208..212].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(bounds(&data).is_err());
        Ok(())
    }

    #[test]
    fn cs16_studio_translation_repeats_and_rejects_empty_runs() -> Result<()> {
        // First axis points to two samples (-2, 4) and one repeated frame.
        let mut anim = vec![6, 0, 0, 0, 0, 0, 2, 3, 254, 255, 4, 0];
        assert_eq!(translations(&anim, 0, 3)?, [-2., 4.]);
        anim[7] = 0;
        assert!(translations(&anim, 0, 3).is_err());
        Ok(())
    }
}
