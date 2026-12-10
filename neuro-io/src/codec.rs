//! Little-endian sample decoding shared by the binary formats.

use crate::sample::SampleType;

/// Decodes `out.len()` contiguous samples from `bytes`, applying `value * gain + offset`.
pub fn decode_into(ty: SampleType, bytes: &[u8], out: &mut [f32], gain: f64, offset: f64) {
    macro_rules! run {
        ($t:ty, $n:expr) => {
            for (o, b) in out.iter_mut().zip(bytes.chunks_exact($n)) {
                let v = <$t>::from_le_bytes(b.try_into().unwrap()) as f64;
                *o = (v * gain + offset) as f32;
            }
        };
    }
    // Unity scaling of float32 is the common case (TDT streams): skip the f64 round trip
    if ty == SampleType::F32 && gain == 1.0 && offset == 0.0 {
        for (o, b) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *o = f32::from_le_bytes(*b);
        }
        return;
    }
    match ty {
        SampleType::I8 => run!(i8, 1),
        SampleType::I16 => run!(i16, 2),
        SampleType::U16 => run!(u16, 2),
        SampleType::I32 => run!(i32, 4),
        SampleType::I64 => run!(i64, 8),
        SampleType::F32 => run!(f32, 4),
        SampleType::F64 => run!(f64, 8),
    }
}

/// Bytes of interleaved frames decoded at a time: a block stays in cache while every requested
/// channel's row of it is written.
const BLOCK_BYTES: usize = 256 << 10;

/// Channels written together per pass over a block: each frame is read once for the group, and
/// the group's rows advance side by side.
const GROUP: usize = 16;

/// Decodes channels of time-major (interleaved) frames into channel-major rows: `frames` holds
/// `n` frames of `frame_bytes` each; channel `i` sits at byte `cols[i]` of a frame, stored as
/// `ty` (little-endian), and becomes `out[i * n..(i + 1) * n]` as `value * scale[i].0 +
/// scale[i].1`. Block by block, 16 channels at a time: the block is read from cache and the
/// group's rows are written contiguously.
pub fn deinterleave_into(
    ty: SampleType,
    frames: &[u8],
    frame_bytes: usize,
    cols: &[usize],
    scale: &[(f64, f64)],
    out: &mut [f32],
) {
    let n = frames.len() / frame_bytes.max(1);
    debug_assert_eq!(out.len(), cols.len() * n);
    debug_assert_eq!(cols.len(), scale.len());
    let cols: Vec<(usize, f64, f64)> = cols.iter().zip(scale).map(|(&c, &(g, o))| (c, g, o)).collect();
    macro_rules! run {
        ($t:ty, $w:expr) => {
            transpose(frames, frame_bytes, &cols, n, out, |d, frame, (c, g, o)| {
                let v = <$t>::from_le_bytes(frame[c..c + $w].try_into().unwrap()) as f64;
                *d = (v * g + o) as f32;
            })
        };
    }
    match ty {
        SampleType::I8 => run!(i8, 1),
        SampleType::I16 => run!(i16, 2),
        SampleType::U16 => run!(u16, 2),
        SampleType::I32 => run!(i32, 4),
        SampleType::I64 => run!(i64, 8),
        SampleType::F32 => run!(f32, 4),
        SampleType::F64 => run!(f64, 8),
    }
}

/// [`deinterleave_into`] without decoding: each channel's stored bytes (`width` per sample),
/// channel-major into `out` (`cols.len() * n * width` bytes).
pub fn deinterleave_stored(frames: &[u8], frame_bytes: usize, cols: &[usize], width: usize, out: &mut [u8]) {
    let n = frames.len() / frame_bytes.max(1);
    debug_assert_eq!(out.len(), cols.len() * n * width);
    fn copy<const W: usize>(frames: &[u8], frame_bytes: usize, cols: &[usize], n: usize, out: &mut [u8]) {
        let (out, _) = out.as_chunks_mut::<W>();
        transpose(frames, frame_bytes, cols, n, out, |d, frame, c| {
            *d = frame[c..c + W].try_into().unwrap();
        });
    }
    match width {
        1 => copy::<1>(frames, frame_bytes, cols, n, out),
        2 => copy::<2>(frames, frame_bytes, cols, n, out),
        3 => copy::<3>(frames, frame_bytes, cols, n, out),
        4 => copy::<4>(frames, frame_bytes, cols, n, out),
        8 => copy::<8>(frames, frame_bytes, cols, n, out),
        _ => {
            for (i, &c) in cols.iter().enumerate() {
                let row = &mut out[i * n * width..(i + 1) * n * width];
                for (dst, frame) in row.chunks_exact_mut(width).zip(frames.chunks_exact(frame_bytes)) {
                    dst.copy_from_slice(&frame[c..c + width]);
                }
            }
        }
    }
}

/// Writes `put(&mut out[i * n + t], frame t, cols[i])` for every channel `i` and frame `t`:
/// block by block, [`GROUP`] channels at a time, then the remaining channels one by one.
#[inline(always)]
fn transpose<T, C: Copy>(
    frames: &[u8],
    frame_bytes: usize,
    cols: &[C],
    n: usize,
    out: &mut [T],
    put: impl Fn(&mut T, &[u8], C),
) {
    if n == 0 || cols.is_empty() {
        return;
    }
    let mut rows: Vec<&mut [T]> = out.chunks_mut(n).take(cols.len()).collect();
    let block = (BLOCK_BYTES / frame_bytes.max(1)).max(16) * frame_bytes;
    let mut t0 = 0;
    for chunk in frames[..n * frame_bytes].chunks(block) {
        let m = chunk.len() / frame_bytes;
        let (groups, rest) = rows.as_chunks_mut::<GROUP>();
        let mut g = 0;
        for group in groups {
            let at: [C; GROUP] = std::array::from_fn(|j| cols[g + j]);
            let mut it = group.iter_mut();
            let dst: [&mut [T]; GROUP] = std::array::from_fn(|_| &mut it.next().unwrap()[t0..t0 + m]);
            for (s, frame) in chunk.chunks_exact(frame_bytes).enumerate() {
                for j in 0..GROUP {
                    put(&mut dst[j][s], frame, at[j]);
                }
            }
            g += GROUP;
        }
        for (row, &c) in rest.iter_mut().zip(&cols[g..]) {
            for (d, frame) in row[t0..t0 + m].iter_mut().zip(chunk.chunks_exact(frame_bytes)) {
                put(d, frame, c);
            }
        }
        t0 += m;
    }
}

/// Each channel's `(gain, offset)` from stored values, then `rescale` (when given) on top.
#[cfg(any(feature = "blackrock", feature = "openephys", feature = "raw", feature = "spikeglx"))]
pub(crate) fn composed(
    info: &crate::RecordingInfo,
    channels: &[usize],
    rescale: Option<&[(f64, f64)]>,
) -> Vec<(f64, f64)> {
    channels
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let (g, o) = (info.channels[c].gain, info.channels[c].offset);
            match rescale {
                Some(r) => (g * r[i].0, o * r[i].0 + r[i].1),
                None => (g, o),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_types_and_scaling() {
        let bytes: Vec<u8> = [-2i16, 3].iter().flat_map(|v| v.to_le_bytes()).collect();
        let mut out = [0.0f32; 2];
        decode_into(SampleType::I16, &bytes, &mut out, 0.5, 1.0);
        assert_eq!(out, [0.0, 2.5]);

        let bytes: Vec<u8> = [1.5f32, -4.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        decode_into(SampleType::F32, &bytes, &mut out, 1.0, 0.0);
        assert_eq!(out, [1.5, -4.0]);

        let bytes: Vec<u8> = [7.25f64].iter().flat_map(|v| v.to_le_bytes()).collect();
        decode_into(SampleType::F64, &bytes, &mut out[..1], 2.0, 0.0);
        assert_eq!(out[0], 14.5);
    }

    /// Every sample type, frames wider than a block (several blocks, the last partial), a
    /// subset of the channels in another order: the same values as decoding sample by sample.
    #[test]
    fn deinterleave_matches_sample_by_sample() {
        let types = [
            SampleType::I8,
            SampleType::I16,
            SampleType::U16,
            SampleType::I32,
            SampleType::I64,
            SampleType::F32,
            SampleType::F64,
        ];
        for ty in types {
            let (columns, w) = (40usize, ty.bytes());
            let frame = columns * w;
            // More frames than one block holds, not a multiple of it
            let n = 2 * (BLOCK_BYTES / frame) + 37;
            let frames: Vec<u8> = (0..n * frame).map(|b| (b * 31 % 251) as u8).collect();
            // Two groups of 16 plus a remainder, reversed, with a repeat
            let picked: Vec<usize> = (0..columns).rev().chain([5, 5, 0]).collect();
            let cols: Vec<usize> = picked.iter().map(|&c| c * w).collect();
            let scale: Vec<(f64, f64)> = (0..picked.len()).map(|i| (0.5 + i as f64, 1.0 - i as f64)).collect();
            let mut out = vec![0.0f32; picked.len() * n];
            deinterleave_into(ty, &frames, frame, &cols, &scale, &mut out);
            let mut stored = vec![0u8; picked.len() * n * w];
            deinterleave_stored(&frames, frame, &cols, w, &mut stored);
            for (i, &c) in cols.iter().enumerate() {
                for t in 0..n {
                    let at = t * frame + c;
                    let mut one = [0.0f32];
                    decode_into(ty, &frames[at..at + w], &mut one, scale[i].0, scale[i].1);
                    assert_eq!(out[i * n + t].to_bits(), one[0].to_bits(), "{ty:?} channel {i} sample {t}");
                    assert_eq!(&stored[(i * n + t) * w..(i * n + t + 1) * w], &frames[at..at + w]);
                }
            }
        }
    }
}
