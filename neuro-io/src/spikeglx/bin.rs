//! A `.bin` file: little-endian int16, every saved channel interleaved per sample (time-major).
//! A [`BinRecording`] exposes a subset of its columns (e.g. the neural channels, or the sync word)
//! as one [`Recording`], reading straight from the memory-mapped file.

use std::ops::Range;
use std::sync::Arc;

use super::mtscomp::MtscompRecording;
use crate::codec::{composed, deinterleave_into, deinterleave_stored};
use crate::mapped::MappedFile;
use crate::sample::SampleType;
use crate::{Recording, RecordingInfo, Result, check_read};

/// A subset of the columns of a `.bin` file (int16, time-major), memory-mapped.
pub struct BinRecording {
    info: RecordingInfo,
    file: Arc<MappedFile>,
    /// Saved channels per sample (file columns).
    columns: usize,
    /// File column of each channel of this recording.
    selected: Vec<usize>,
}

impl BinRecording {
    /// `info.samples` must not exceed the complete samples in `file`.
    pub fn new(info: RecordingInfo, file: Arc<MappedFile>, columns: usize, selected: Vec<usize>) -> Self {
        debug_assert_eq!(info.channels.len(), selected.len());
        Self { info, file, columns, selected }
    }

    /// The interleaved frames of `samples` and each channel's byte within a frame.
    fn frames(&self, channels: &[usize], samples: &Range<u64>) -> (&[u8], usize, Vec<usize>) {
        let row = self.columns * 2;
        let bytes = &self.file.bytes()[samples.start as usize * row..samples.end as usize * row];
        (bytes, row, channels.iter().map(|&c| self.selected[c] * 2).collect())
    }

    fn decode(
        &self,
        channels: &[usize],
        samples: Range<u64>,
        out: &mut [f32],
        rescale: Option<&[(f64, f64)]>,
    ) -> Result<()> {
        check_read(&self.info, channels, &samples, out.len())?;
        let scale = composed(&self.info, channels, rescale);
        let (frames, row, cols) = self.frames(channels, &samples);
        deinterleave_into(SampleType::I16, frames, row, &cols, &scale, out);
        Ok(())
    }
}

impl Recording for BinRecording {
    fn info(&self) -> &RecordingInfo {
        &self.info
    }

    fn read(&self, channels: &[usize], samples: Range<u64>, out: &mut [f32]) -> Result<()> {
        self.decode(channels, samples, out, None)
    }

    fn read_rescaled(
        &self,
        channels: &[usize],
        samples: Range<u64>,
        out: &mut [f32],
        rescale: &[(f64, f64)],
    ) -> Result<()> {
        self.decode(channels, samples, out, Some(rescale))
    }

    fn read_stored(&self, channels: &[usize], samples: Range<u64>, out: &mut [u8]) -> Result<bool> {
        let n = check_read(&self.info, channels, &samples, out.len() / 2)?;
        if out.len() != channels.len() * n * 2 {
            return Err(crate::Error::BufferSize { expected: channels.len() * n * 2, actual: out.len() });
        }
        let (frames, row, cols) = self.frames(channels, &samples);
        deinterleave_stored(frames, row, &cols, 2, out);
        Ok(true)
    }
}

/// A subset of the columns of an mtscomp `.cbin` (int16 once decoded), with the SpikeGLX channel
/// names and scaling: what [`BinRecording`] is for a `.bin`.
pub struct CbinRecording {
    info: RecordingInfo,
    file: Arc<MtscompRecording>,
    /// File column of each channel of this recording.
    selected: Vec<usize>,
}

impl CbinRecording {
    /// `info.samples` must not exceed the samples of `file`.
    pub fn new(info: RecordingInfo, file: Arc<MtscompRecording>, selected: Vec<usize>) -> Self {
        debug_assert_eq!(info.channels.len(), selected.len());
        Self { info, file, selected }
    }

    fn columns(&self, channels: &[usize]) -> Vec<usize> {
        channels.iter().map(|&c| self.selected[c]).collect()
    }
}

impl Recording for CbinRecording {
    fn info(&self) -> &RecordingInfo {
        &self.info
    }

    fn read(&self, channels: &[usize], samples: Range<u64>, out: &mut [f32]) -> Result<()> {
        let n = check_read(&self.info, channels, &samples, out.len())?;
        let mut raw = vec![0u8; channels.len() * n * 2];
        self.file.read_stored(&self.columns(channels), samples, &mut raw)?;
        for (i, (dst, src)) in out.chunks_exact_mut(n.max(1)).zip(raw.chunks_exact(n.max(1) * 2)).enumerate() {
            let c = &self.info.channels[channels[i]];
            for (o, b) in dst.iter_mut().zip(src.as_chunks::<2>().0) {
                *o = (i16::from_le_bytes(*b) as f64 * c.gain + c.offset) as f32;
            }
        }
        Ok(())
    }

    fn read_stored(&self, channels: &[usize], samples: Range<u64>, out: &mut [u8]) -> Result<bool> {
        let n = check_read(&self.info, channels, &samples, out.len() / 2)?;
        if out.len() != channels.len() * n * 2 {
            return Err(crate::Error::BufferSize { expected: channels.len() * n * 2, actual: out.len() });
        }
        self.file.read_stored(&self.columns(channels), samples, out)
    }

    fn chunk_samples(&self) -> Option<u64> {
        self.file.chunk_samples()
    }
}
