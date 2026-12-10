//! A raw binary recording with a JSON sidecar: `<name>.bin` and `<name>.meta` (or `<name>.json`)
//! saying how to read it, as dsp-kitchen and Kilosort's test data write them:
//!
//! ```json
//! { "channels": 385, "sample_rate_hz": 30000.0, "format": "int16", "order": "time_major",
//!   "gain_uv": 2.34375, "offset_uv": 0.0, "header_bytes": 0, "samples": 1350000 }
//! ```
//!
//! Read: int16, time-major, no header (what every such file seen so far is); other layouts are
//! refused with what they are. The values are kept as stored (int16); the gain says volts (from
//! `gain_uv`), as the other readers do, so NWB writes an ElectricalSeries in volts. The sidecar
//! has no geometry: one electrode group, an electrode per channel, without positions.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;

use crate::flat::BinRecording;
use crate::mapped::MappedFile;
use crate::provenance::Provenance;
use crate::reader::{Detection, Reader};
use crate::recording::{Calibration, ChannelInfo, SignalKind};
use crate::sample::SampleType;
use crate::{ChannelRef, Dataset, Electrode, ElectrodeGroup, Error, MemoryOrder, OpenOptions, RecordingInfo, Result};

/// The sidecar.
#[derive(Debug, Clone, Deserialize)]
pub struct RawMeta {
    /// Channels per sample.
    pub channels: usize,
    /// Samples per second.
    pub sample_rate_hz: f64,
    /// Sample type (`int16`).
    #[serde(default = "int16")]
    pub format: String,
    /// `time_major` (interleaved) or `channel_major`.
    #[serde(default = "time_major")]
    pub order: String,
    /// µV per stored unit.
    #[serde(default = "one")]
    pub gain_uv: f64,
    /// µV added after the gain.
    #[serde(default)]
    pub offset_uv: f64,
    /// Bytes before the first sample.
    #[serde(default)]
    pub header_bytes: u64,
    /// Samples per channel, when said (else from the file's size).
    #[serde(default)]
    pub samples: Option<u64>,
}

fn int16() -> String {
    "int16".into()
}
fn time_major() -> String {
    "time_major".into()
}
fn one() -> f64 {
    1.0
}

/// The sidecar of `bin`: `<name>.meta`, else `<name>.json`, holding JSON.
pub fn sidecar(bin: &Path) -> Option<PathBuf> {
    ["meta", "json"]
        .into_iter()
        .map(|ext| bin.with_extension(ext))
        .find(|p| std::fs::read(p).ok().is_some_and(|b| b.iter().find(|c| !c.is_ascii_whitespace()) == Some(&b'{')))
}

/// The `.bin` of `path` (the file itself, or the `.bin` beside a sidecar).
fn bin_of(path: &Path) -> Option<PathBuf> {
    let ext = path.extension()?.to_str()?;
    match ext {
        "bin" => Some(path.to_path_buf()),
        "meta" | "json" => Some(path.with_extension("bin")).filter(|b| b.is_file()),
        _ => None,
    }
}

/// Raw binary + JSON sidecar.
pub struct Raw;

impl Reader for Raw {
    fn name(&self) -> &'static str {
        "raw"
    }
    fn version(&self) -> &'static str {
        crate::VERSION
    }
    fn description(&self) -> &'static str {
        "Raw binary recording (.bin) with a JSON sidecar (.meta or .json)"
    }
    fn opens(&self) -> &'static str {
        "the .bin file (its .meta or .json beside it)"
    }
    fn versions(&self) -> &'static [&'static str] {
        &["int16, time-major, no header"]
    }

    fn detect(&self, path: &Path) -> Option<Detection> {
        let bin = bin_of(path)?;
        let meta = sidecar(&bin)?;
        let parsed: RawMeta = serde_json::from_slice(&std::fs::read(meta).ok()?).ok()?;
        // A SpikeGLX .meta is key=value text, never JSON: no overlap
        (parsed.channels > 0 && parsed.sample_rate_hz > 0.0).then_some(Detection {
            format: "raw",
            version: None,
            confidence: 0.9,
        })
    }

    fn open(&self, path: &Path, _options: &OpenOptions) -> Result<Dataset> {
        let bin = bin_of(path).ok_or_else(|| Error::Unsupported(format!("{}: not a .bin", path.display())))?;
        let meta_path = sidecar(&bin)
            .ok_or_else(|| Error::Unsupported(format!("{}: no JSON .meta or .json beside it", bin.display())))?;
        let meta: RawMeta = serde_json::from_slice(&std::fs::read(&meta_path).map_err(|e| Error::io(&meta_path, e))?)
            .map_err(|e| Error::Unsupported(format!("{}: {e}", meta_path.display())))?;
        if meta.format != "int16" || meta.order != "time_major" || meta.header_bytes != 0 {
            return Err(Error::Unsupported(format!(
                "{}: {} {} with a {}-byte header (read: int16, time_major, no header)",
                meta_path.display(),
                meta.format,
                meta.order,
                meta.header_bytes
            )));
        }
        let file = Arc::new(MappedFile::open(&bin)?);
        let row = meta.channels as u64 * 2;
        let in_file = file.bytes().len() as u64 / row;
        let samples = meta.samples.unwrap_or(in_file);
        if samples > in_file {
            return Err(Error::Unsupported(format!(
                "{}: says {samples} samples, the file holds {in_file}",
                meta_path.display()
            )));
        }
        let name = bin.file_stem().map_or_else(|| "raw".into(), |n| n.to_string_lossy().into_owned());
        let info = RecordingInfo {
            name: "raw".into(),
            description: format!("{name}: raw int16 recording"),
            channels: (0..meta.channels)
                .map(|c| ChannelInfo {
                    name: format!("ch{c}"),
                    gain: meta.gain_uv * 1e-6,
                    offset: meta.offset_uv * 1e-6,
                })
                .collect(),
            samples,
            sample_rate: meta.sample_rate_hz,
            start_time: 0.0,
            unit: "V".into(),
            calibration: Calibration::Known,
            kind: SignalKind::Electrical,
            stored_as: SampleType::I16,
            order: MemoryOrder::TimeMajor,
            storage: "bin".into(),
            metadata: BTreeMap::new(),
        };
        let mut s = Dataset::default();
        let group = "raw";
        s.electrode_groups.push(ElectrodeGroup {
            name: group.into(),
            description: format!("{} channels of {name} (no geometry in its sidecar)", meta.channels),
            location: "unknown".into(),
            device: None,
        });
        s.electrodes = (0..meta.channels)
            .map(|c| Electrode {
                name: format!("ch{c}"),
                group: group.into(),
                channels: vec![ChannelRef { recording: "raw".into(), channel: c }],
                ..Default::default()
            })
            .collect();
        s.recordings.push(Arc::new(BinRecording::new(info, file, meta.channels, (0..meta.channels).collect())));
        s.provenance = Provenance::new("raw");
        s.provenance.add_file(bin);
        s.provenance.add_file(meta_path);
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_raw_bin_with_its_json_meta_is_read_as_stored() {
        let dir = std::env::temp_dir().join(format!("neuro-io-raw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 3 channels, 4 samples, interleaved
        let values: Vec<i16> = (0..12).map(|v| v * 10 - 50).collect();
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir.join("rec.bin"), &bytes).unwrap();
        std::fs::write(
            dir.join("rec.meta"),
            r#"{"channels": 3, "sample_rate_hz": 1000.0, "format": "int16", "order": "time_major", "gain_uv": 0.5}"#,
        )
        .unwrap();
        assert!(Raw.detect(&dir.join("rec.bin")).is_some());
        assert!(Raw.detect(&dir.join("rec.meta")).is_some(), "the sidecar opens it too");
        let s = crate::testkit::check_reader(&Raw, &dir.join("rec.bin"), &OpenOptions::default());
        let rec = &s.recordings[0];
        assert_eq!((rec.info().samples, rec.info().channels.len()), (4, 3));
        let mut out = vec![0.0f32; 4];
        rec.read(&[1], 0..4, &mut out).unwrap();
        // Channel 1: stored -40, -10, 20, 50 → × 0.5 µV, in volts
        assert_eq!(out, [-20e-6, -5e-6, 10e-6, 25e-6]);
        assert_eq!(rec.info().unit, "V");
        assert_eq!((s.electrodes.len(), s.electrode_groups.len()), (3, 1));
        // A SpikeGLX-style text .meta is not ours
        std::fs::write(dir.join("rec.meta"), "nSavedChans=3\nimSampRate=1000\n").unwrap();
        assert!(Raw.detect(&dir.join("rec.bin")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
