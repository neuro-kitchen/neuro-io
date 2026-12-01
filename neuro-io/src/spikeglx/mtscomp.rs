//! mtscomp-compressed recordings (`.cbin` + `.ch`), the format of IBL's public raw data.
//!
//! The `.ch` JSON lists chunk boundaries (in samples) and byte offsets. Each chunk is an int16
//! `[samples, channels]` block, differenced along time (and optionally channels), serialized in
//! `chunk_order` (`F` = channel-major within the chunk) and zlib-compressed. Chunks decode
//! independently: a read decodes the chunks it overlaps in parallel and keeps them for the next
//! read (sequential and overlapping reads share their boundary chunks).
//!
//! Samples are served as stored (int16 counts, unit `a.u.`, calibration unknown): the SpikeGLX
//! `.meta` next to a `.cbin` gives the scaling ([`MtscompRecording::with_info`]).

use std::io::Read;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::mapped::MappedFile;
use crate::{
    Calibration, ChannelInfo, Error, MemoryOrder, Recording, RecordingInfo, Result, SampleType, SignalKind, check_read,
};
use flate2::read::ZlibDecoder;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct ChFile {
    chunk_bounds: Vec<u64>,
    chunk_offsets: Vec<u64>,
    n_channels: usize,
    sample_rate: f64,
    dtype: String,
    #[serde(default = "yes")]
    do_time_diff: bool,
    #[serde(default)]
    do_spatial_diff: bool,
    #[serde(default = "fortran")]
    chunk_order: String,
}

fn yes() -> bool {
    true
}
fn fortran() -> String {
    "F".into()
}

/// Channel-major int16 samples of one chunk: `[channel * n + sample]`.
type Chunk = Arc<Vec<i16>>;

/// An mtscomp `.cbin` + `.ch` pair, read chunk by chunk.
pub struct MtscompRecording {
    info: RecordingInfo,
    map: MappedFile,
    ch: ChFile,
    /// Decoded chunks of the most recent read, as `(chunk index, samples)`.
    cache: Mutex<Vec<(usize, Chunk)>>,
}

impl MtscompRecording {
    /// The `.ch` file next to `cbin`.
    pub fn ch_path(cbin: &Path) -> PathBuf {
        cbin.with_extension("ch")
    }

    /// Opens `cbin` with its `.ch` chunk table.
    pub fn open(cbin: &Path) -> Result<Self> {
        let ch_path = Self::ch_path(cbin);
        let text = std::fs::read_to_string(&ch_path).map_err(|e| Error::io(&ch_path, e))?;
        let ch: ChFile =
            serde_json::from_str(&text).map_err(|e| Error::format("mtscomp", format!("{}: {e}", ch_path.display())))?;
        if SampleType::from_name(&ch.dtype) != Some(SampleType::I16) {
            return Err(Error::Unsupported(format!("mtscomp dtype {} (only int16)", ch.dtype)));
        }
        if ch.chunk_bounds.len() < 2 || ch.chunk_bounds.len() != ch.chunk_offsets.len() || ch.n_channels == 0 {
            return Err(Error::format("mtscomp", format!("{} has inconsistent chunk tables", ch_path.display())));
        }
        let map = MappedFile::open(cbin)?;
        if *ch.chunk_offsets.last().unwrap() > map.len() {
            return Err(Error::format(
                "mtscomp",
                format!("{} is shorter than its chunk table (incomplete download?)", cbin.display()),
            ));
        }

        let name = cbin.file_name().map_or_else(|| "recording.cbin".into(), |n| n.to_string_lossy().into_owned());
        let samples = *ch.chunk_bounds.last().unwrap();
        if !(ch.sample_rate.is_finite() && ch.sample_rate > 0.0) {
            return Err(Error::format(
                "mtscomp",
                format!("{}: sample rate {} is not positive", ch_path.display(), ch.sample_rate),
            ));
        }
        let mut info = RecordingInfo {
            name,
            description: "mtscomp-compressed recording".into(),
            channels: (0..ch.n_channels).map(|c| ChannelInfo::unity(format!("ch{c}"))).collect(),
            samples,
            sample_rate: ch.sample_rate,
            start_time: 0.0,
            unit: "a.u.".into(),
            calibration: Calibration::Unknown {
                note: "mtscomp stores int16 counts; the scale is in the SpikeGLX .meta".into(),
            },
            kind: SignalKind::Other,
            stored_as: SampleType::I16,
            order: MemoryOrder::TimeMajor,
            storage: "mtscomp".into(),
            metadata: Default::default(),
        };
        info.metadata.insert("compression".into(), "mtscomp".into());
        Ok(Self { info, map, ch, cache: Mutex::new(Vec::new()) })
    }

    /// Replaces the descriptor (SpikeGLX sets names, gains and geometry); keeps `samples`.
    pub fn with_info(mut self, info: RecordingInfo) -> Self {
        let samples = self.info.samples;
        self.info = RecordingInfo { samples, ..info };
        self
    }

    /// Number of compressed chunks.
    pub fn chunk_count(&self) -> usize {
        self.ch.chunk_bounds.len() - 1
    }

    /// Decoded chunks `range`, reusing those of the previous read and decoding the rest in
    /// parallel (at most `available_parallelism()` threads). The cache then holds `range`.
    fn chunks(&self, range: Range<usize>) -> Result<Vec<Chunk>> {
        let mut out: Vec<Option<Chunk>> = {
            let cache = self.cache.lock().unwrap();
            range.clone().map(|i| cache.iter().find(|(c, _)| *c == i).map(|(_, v)| v.clone())).collect()
        };
        let missing: Vec<usize> = out.iter().enumerate().filter(|(_, c)| c.is_none()).map(|(k, _)| k).collect();
        if !missing.is_empty() {
            let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).min(missing.len());
            let next = AtomicUsize::new(0);
            let decoded: Vec<Mutex<Option<Result<Chunk>>>> = missing.iter().map(|_| Mutex::new(None)).collect();
            std::thread::scope(|scope| {
                for _ in 0..workers {
                    scope.spawn(|| {
                        loop {
                            let j = next.fetch_add(1, Ordering::Relaxed);
                            let Some(&k) = missing.get(j) else { break };
                            *decoded[j].lock().unwrap() = Some(self.decode(range.start + k).map(Arc::new));
                        }
                    });
                }
            });
            for (&k, d) in missing.iter().zip(decoded) {
                out[k] = Some(d.into_inner().unwrap().expect("every missing chunk decoded")?);
            }
        }
        let out: Vec<Chunk> = out.into_iter().map(|c| c.expect("filled")).collect();
        *self.cache.lock().unwrap() = range.zip(out.iter().cloned()).collect();
        Ok(out)
    }

    fn decode(&self, idx: usize) -> Result<Vec<i16>> {
        let nch = self.ch.n_channels;
        let ns = (self.ch.chunk_bounds[idx + 1] - self.ch.chunk_bounds[idx]) as usize;
        let (o0, o1) = (self.ch.chunk_offsets[idx] as usize, self.ch.chunk_offsets[idx + 1] as usize);

        let mut bytes = Vec::with_capacity(ns * nch * 2);
        ZlibDecoder::new(&self.map.bytes()[o0..o1])
            .read_to_end(&mut bytes)
            .map_err(|e| Error::format("mtscomp", format!("mtscomp chunk {idx} is corrupted: {e}")))?;
        if bytes.len() != ns * nch * 2 {
            return Err(Error::format(
                "mtscomp",
                format!("mtscomp chunk {idx}: {} bytes, expected {}", bytes.len(), ns * nch * 2),
            ));
        }
        let stored = bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes([b[0], b[1]]));

        // To channel-major
        let mut x: Vec<i16> = if self.ch.chunk_order == "F" {
            stored.collect()
        } else {
            let rows: Vec<i16> = stored.collect();
            let mut t = vec![0i16; rows.len()];
            for s in 0..ns {
                for c in 0..nch {
                    t[c * ns + s] = rows[s * nch + c];
                }
            }
            t
        };

        // Undo the differencing in reverse order (channels, then time); numpy wraps int16
        if self.ch.do_spatial_diff {
            for c in 1..nch {
                for s in 0..ns {
                    x[c * ns + s] = x[c * ns + s].wrapping_add(x[(c - 1) * ns + s]);
                }
            }
        }
        if self.ch.do_time_diff {
            for row in x.chunks_exact_mut(ns.max(1)) {
                for s in 1..ns {
                    row[s] = row[s].wrapping_add(row[s - 1]);
                }
            }
        }
        Ok(x)
    }
}

impl Recording for MtscompRecording {
    fn info(&self) -> &RecordingInfo {
        &self.info
    }

    /// The first chunk's length (mtscomp chunks are equal except the last).
    fn chunk_samples(&self) -> Option<u64> {
        Some(self.ch.chunk_bounds[1] - self.ch.chunk_bounds[0])
    }

    fn read_stored(&self, channels: &[usize], samples: Range<u64>, out: &mut [u8]) -> Result<bool> {
        if !out.len().is_multiple_of(2) {
            return Err(Error::BufferSize { expected: out.len() + 1, actual: out.len() });
        }
        let n = check_read(&self.info, channels, &samples, out.len() / 2)?;
        if n == 0 {
            return Ok(true);
        }
        let bounds = &self.ch.chunk_bounds;
        let first = bounds.partition_point(|&b| b <= samples.start) - 1;
        let last = bounds.partition_point(|&b| b < samples.end) - 1;
        let chunks = self.chunks(first..last + 1)?;
        for (idx, chunk) in (first..=last).zip(&chunks) {
            let (b0, b1) = (bounds[idx], bounds[idx + 1]);
            let ns = (b1 - b0) as usize;
            let (s0, s1) = (samples.start.max(b0), samples.end.min(b1));
            let (src0, len, dst0) = ((s0 - b0) as usize, (s1 - s0) as usize, (s0 - samples.start) as usize);
            for (dst, &ch) in out.chunks_exact_mut(n * 2).zip(channels) {
                let src = &chunk[ch * ns + src0..ch * ns + src0 + len];
                for (o, &v) in dst[dst0 * 2..(dst0 + len) * 2].as_chunks_mut::<2>().0.iter_mut().zip(src) {
                    o.copy_from_slice(&v.to_le_bytes());
                }
            }
        }
        Ok(true)
    }

    fn read(&self, channels: &[usize], samples: Range<u64>, out: &mut [f32]) -> Result<()> {
        let n = check_read(&self.info, channels, &samples, out.len())?;
        if n == 0 {
            return Ok(());
        }
        let bounds = &self.ch.chunk_bounds;
        let first = bounds.partition_point(|&b| b <= samples.start) - 1;
        let last = bounds.partition_point(|&b| b < samples.end) - 1;
        let chunks = self.chunks(first..last + 1)?;
        for (idx, chunk) in (first..=last).zip(&chunks) {
            let (b0, b1) = (bounds[idx], bounds[idx + 1]);
            let ns = (b1 - b0) as usize;
            let (s0, s1) = (samples.start.max(b0), samples.end.min(b1));
            let (src0, len, dst0) = ((s0 - b0) as usize, (s1 - s0) as usize, (s0 - samples.start) as usize);
            for (dst, &ch) in out.chunks_exact_mut(n).zip(channels) {
                let c = &self.info.channels[ch];
                let src = &chunk[ch * ns + src0..ch * ns + src0 + len];
                for (o, &v) in dst[dst0..dst0 + len].iter_mut().zip(src) {
                    *o = (v as f64 * c.gain + c.offset) as f32;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::ZlibEncoder;
    use std::io::Write;

    /// Writes a `.cbin`/`.ch` pair the way mtscomp does (time diff, `F` order, zlib).
    pub(crate) fn write_cbin(path: &Path, data: &[Vec<i16>], chunk: usize, spatial: bool) {
        let (nch, ns) = (data.len(), data[0].len());
        let mut bounds = vec![0u64];
        let mut offsets = vec![0u64];
        let mut out = Vec::new();
        let mut b0 = 0;
        while b0 < ns {
            let b1 = (b0 + chunk).min(ns);
            let mut x: Vec<Vec<i16>> = data.iter().map(|c| c[b0..b1].to_vec()).collect();
            for c in &mut x {
                for s in (1..c.len()).rev() {
                    c[s] = c[s].wrapping_sub(c[s - 1]);
                }
            }
            if spatial {
                for c in (1..nch).rev() {
                    for s in 0..x[c].len() {
                        x[c][s] = x[c][s].wrapping_sub(x[c - 1][s]);
                    }
                }
            }
            let raw: Vec<u8> = x.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
            let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
            enc.write_all(&raw).unwrap();
            out.extend(enc.finish().unwrap());
            bounds.push(b1 as u64);
            offsets.push(out.len() as u64);
            b0 = b1;
        }
        std::fs::write(path, out).unwrap();
        let ch = serde_json::json!({
            "version": "1.0", "algorithm": "zlib", "cast": "", "comp_level": -1,
            "chunk_bounds": bounds, "chunk_offsets": offsets, "chunk_order": "F",
            "do_time_diff": true, "do_spatial_diff": spatial, "dtype": "int16",
            "n_channels": nch, "sample_rate": 30000.0, "shape": [ns, nch],
        });
        std::fs::write(MtscompRecording::ch_path(path), ch.to_string()).unwrap();
    }

    #[test]
    fn test_decodes_across_chunks_with_wrapping() {
        let dir = std::env::temp_dir().join(format!("neuro_io_mts_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Large steps force int16 wrap-around in the differences
        let data: Vec<Vec<i16>> = (0..3)
            .map(|c| (0..1000).map(|s| if (s / 7 + c) % 2 == 0 { 32000 } else { -32000 } as i16).collect())
            .collect();
        for spatial in [false, true] {
            let path = dir.join(format!("rec_{spatial}.cbin"));
            write_cbin(&path, &data, 300, spatial);
            let rec = MtscompRecording::open(&path).unwrap();
            assert_eq!(rec.chunk_count(), 4);
            assert_eq!(rec.info().samples, 1000);
            let mut out = vec![0.0; 2 * 400];
            rec.read(&[2, 0], 250..650, &mut out).unwrap();
            let expect: Vec<f32> =
                [2usize, 0].iter().flat_map(|&c| data[c][250..650].iter().map(|&v| v as f32)).collect();
            assert_eq!(out, expect, "spatial diff {spatial}");

            // Every chunk at once (parallel decode), then windows that reuse the previous read's
            // chunks, and a read ending exactly on a chunk boundary
            for (range, chans) in
                [(0u64..1000u64, vec![0usize, 1, 2]), (590..910, vec![1]), (600..900, vec![2, 1]), (0..300, vec![0])]
            {
                let n = (range.end - range.start) as usize;
                let mut out = vec![0.0; chans.len() * n];
                rec.read(&chans, range.clone(), &mut out).unwrap();
                let expect: Vec<f32> = chans
                    .iter()
                    .flat_map(|&c| data[c][range.start as usize..range.end as usize].iter().map(|&v| v as f32))
                    .collect();
                assert_eq!(out, expect, "{range:?} spatial diff {spatial}");
                let mut raw = vec![0u8; chans.len() * n * 2];
                assert!(rec.read_stored(&chans, range.clone(), &mut raw).unwrap());
                let stored: Vec<f32> = raw.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b) as f32).collect();
                assert_eq!(stored, expect, "stored {range:?}");
            }
            assert_eq!(
                rec.cache.lock().unwrap().iter().map(|(i, _)| *i).collect::<Vec<_>>(),
                vec![0],
                "cache holds the last window"
            );
            crate::testkit::check_recording(&rec);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
