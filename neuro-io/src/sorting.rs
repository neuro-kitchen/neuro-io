//! Spike sortings: the neutral [`Sorting`] every sorting format converts to, and which sorting file
//! format a path holds ([`detect_sorting`]).
//!
//! The formats live in their crates (`neuro-io-phy`, `neuro-io-zarr`, `neuro-io-nwb`), each with a
//! `to_sorting()`; detection here only looks at file names, so it needs none of them.

use std::collections::BTreeMap;
use std::path::Path;

use crate::templates::DenseTemplates;

/// A spike sorting, spike by spike (as Phy, `.sorting.zarr` and NWB `/units` store it).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sorting {
    /// Samples per second of the recording that was sorted.
    pub sample_rate: f64,
    /// Samples per channel of that recording, when the files say.
    pub total_samples: Option<u64>,
    /// Sample index of each spike.
    pub spike_samples: Vec<u64>,
    /// Unit id of each spike (same length as `spike_samples`).
    pub spike_units: Vec<u64>,
    /// Every unit id (units without spikes included), in the files' row order: row `i` of
    /// `templates` is unit `unit_ids[i]`.
    pub unit_ids: Vec<u64>,
    /// Amplitude of each spike, when stored (same length as `spike_samples`).
    pub amplitudes: Option<Vec<f32>>,
    /// Templates `[units, samples, channels]`, row `i` for `unit_ids[i]`, when stored.
    pub templates: Option<DenseTemplates>,
    /// Label of a unit (`good`, `mua`, `noise`, `SingleUnit`, …) as the files write it.
    pub labels: BTreeMap<u64, String>,
}

impl Sorting {
    /// Number of spikes.
    pub fn len(&self) -> usize {
        self.spike_samples.len()
    }

    /// `true` without spikes.
    pub fn is_empty(&self) -> bool {
        self.spike_samples.is_empty()
    }

    /// The spike samples of `unit`, in stored order.
    pub fn spikes_of(&self, unit: u64) -> Vec<u64> {
        self.spike_samples.iter().zip(&self.spike_units).filter(|&(_, &u)| u == unit).map(|(&s, _)| s).collect()
    }
}

/// Spike-sorting file formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortingFormat {
    /// Phy / Kilosort folder of `.npy` arrays and `.tsv` tables.
    Phy,
    /// `.sorting.zarr` store.
    SortingZarr,
    /// NWB `/units` table in a `.nwb.zarr` store.
    NwbUnits,
}

impl SortingFormat {
    /// The format a path's name implies: `.nwb.zarr` → NWB units, other `.zarr` → `.sorting.zarr`,
    /// anything else → Phy (the format to write when none is asked for).
    pub fn from_path_name(path: &Path) -> Self {
        let name = path.to_string_lossy();
        if name.ends_with(".nwb.zarr") {
            Self::NwbUnits
        } else if name.ends_with(".zarr") {
            Self::SortingZarr
        } else {
            Self::Phy
        }
    }
}

/// Whether `node_path` exists in `dir` as a Zarr v3 array (`<node>/zarr.json`) or a legacy `.npy`.
fn has_array(dir: &Path, node_path: &str) -> bool {
    let rel = node_path.trim_start_matches('/');
    dir.join(rel).join("zarr.json").is_file() || dir.join(format!("{rel}.npy")).is_file()
}

/// The format of the sorting at `path`, from its contents, else from its name
/// ([`SortingFormat::from_path_name`]).
pub fn detect_sorting(path: &Path) -> SortingFormat {
    // Phy: `spike_times.npy`
    if path.join("spike_times.npy").is_file() {
        return SortingFormat::Phy;
    }
    // NWB: an NWB root with `/units`, or the `units` group itself
    if has_array(path, "/units/spike_times_index")
        || (has_array(path, "/spike_times") && has_array(path, "/spike_times_index"))
    {
        return SortingFormat::NwbUnits;
    }
    if path.join("zarr.json").is_file() && has_array(path, "/spikes/times") {
        return SortingFormat::SortingZarr;
    }
    SortingFormat::from_path_name(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_by_contents_then_name() {
        let dir = std::env::temp_dir().join(format!("neuro_io_sorting_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (phy, nwb, zarr) = (dir.join("phy"), dir.join("a.nwb.zarr"), dir.join("s"));
        std::fs::create_dir_all(&phy).unwrap();
        std::fs::write(phy.join("spike_times.npy"), b"").unwrap();
        std::fs::create_dir_all(nwb.join("units/spike_times_index")).unwrap();
        std::fs::write(nwb.join("units/spike_times_index/zarr.json"), b"{}").unwrap();
        std::fs::create_dir_all(zarr.join("spikes/times")).unwrap();
        std::fs::write(zarr.join("zarr.json"), b"{}").unwrap();
        std::fs::write(zarr.join("spikes/times/zarr.json"), b"{}").unwrap();
        assert_eq!(detect_sorting(&phy), SortingFormat::Phy);
        assert_eq!(detect_sorting(&nwb), SortingFormat::NwbUnits);
        assert_eq!(detect_sorting(&zarr), SortingFormat::SortingZarr);
        assert_eq!(detect_sorting(&dir.join("new.zarr")), SortingFormat::SortingZarr);
        assert_eq!(detect_sorting(&dir.join("out")), SortingFormat::Phy);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn spikes_of_a_unit() {
        let s = Sorting {
            spike_samples: vec![1, 2, 3],
            spike_units: vec![7, 8, 7],
            unit_ids: vec![7, 8],
            ..Default::default()
        };
        assert_eq!((s.len(), s.spikes_of(7)), (3, vec![1, 3]));
    }
}
