//! neuro-io: electrophysiology file formats without analysis. The neutral model every reader
//! produces and every writer consumes, plus the primitives the format crates share.
//!
//! - [`Recording`]: a continuous multi-channel signal read in bounded chunks (channels, rate,
//!   scaling, a sample range at a time), so hours-long files never sit in memory.
//! - [`Dataset`]: everything read from one recording session (recordings, events, snippets,
//!   electrodes, tables, metadata, provenance). [`Dataset::validate`] checks its invariants.
//! - [`Reader`]: what a format module implements to be detected and opened; [`testkit`] holds
//!   the conformance checks every reader runs.
//! - [`Sorting`]: spike times and unit ids of a spike sorting, with optional amplitudes, templates
//!   and labels; [`detect_sorting`] tells which sorting format a path holds.
//! - Primitives: [`Error`], [`SampleType`], little-endian decoding ([`codec`]), memory-mapped files
//!   ([`mapped`]), `.npy` arrays ([`npy`]), probe geometry ([`probe`]), text and time helpers.
//!
//! The formats are modules behind a cargo feature each (none on by default, so the bare crate is
//! the model and primitives with three small dependencies):
//!
//! | Feature | Module |
//! | --- | --- |
//! | `zarr` | [`zarr`]: Zarr v3 groups and arrays (hdmf-zarr convention), `.sorting.zarr` |
//! | `nwb` | [`nwb`]: the NWB 2.11 writer (Zarr v3) and the NWB-zarr reader (implies `zarr`) |
//! | `nwb-hdf5` | NWB on HDF5 (`.nwb`), linking the system HDF5; `nwb-hdf5-static` builds HDF5 from source |
//! | `phy` | [`phy`]: Phy / Kilosort 1–4 folders |
//! | `blackrock`, `intan`, `neuralynx`, `openephys`, `spikeglx`, `tdt` | the vendor readers (`spikeglx` includes mtscomp `.cbin`) |
//! | `raw` | a raw int16 `.bin` with a JSON sidecar (`.meta` / `.json`) |
//! | `readers` | every vendor reader |
//! | `full` | everything but the HDF5 backend |
//!
//! No dependency on any compute or GUI stack: plain `Vec`s and slices.

#![warn(missing_docs)]

/// This crate's version (`neuro-io`, from its `Cargo.toml`): recorded in every conversion's
/// provenance and report, so a problem in a file can be traced to the code that wrote it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// [`VERSION`].
pub fn version() -> &'static str {
    VERSION
}

// Primitives
pub mod codec;
pub mod error;
#[cfg(any(feature = "raw", feature = "spikeglx"))]
pub mod flat;
pub mod mapped;
#[allow(missing_docs)] // from dspk: fields not documented yet
pub mod npy;
#[allow(missing_docs)] // from dspk: fields not documented yet
pub mod probe;
pub mod sample;
pub mod text;
pub mod time;

// The model
pub mod dataset;
pub mod electrodes;
pub mod events;
pub mod issue;
pub mod memory;
pub mod metadata;
pub mod options;
pub mod provenance;
pub mod reader;
pub mod recording;
pub mod snippets;
pub mod sorting;
pub mod table;
#[allow(missing_docs)] // from dspk: fields not documented yet
pub mod templates;
pub mod testkit;
pub mod validate;

// Formats, one feature each
#[cfg(feature = "blackrock")]
pub mod blackrock;
#[cfg(feature = "intan")]
pub mod intan;
#[cfg(feature = "neuralynx")]
pub mod neuralynx;
#[cfg(feature = "nwb-read")]
pub mod nwb;
#[cfg(feature = "openephys")]
pub mod openephys;
#[cfg(feature = "phy")]
#[allow(missing_docs)] // from dspk: fields not documented yet
pub mod phy;
#[cfg(feature = "raw")]
pub mod raw;
#[cfg(feature = "spikeglx")]
pub mod spikeglx;
#[cfg(feature = "tdt")]
pub mod tdt;
#[cfg(feature = "zarr")]
#[allow(missing_docs)] // from dspk: fields not documented yet
pub mod zarr;

pub use dataset::Dataset;
pub use electrodes::{ChannelRef, Electrode, ElectrodeGroup};
pub use error::{Error, Result};
pub use events::EventSeries;
pub use issue::{Issue, Level, Target};
pub use memory::MemoryRecording;
pub use metadata::{DatasetMetadata, Device, Subject};
pub use options::OpenOptions;
pub use provenance::{Checksum, Provenance, SourceFile};
pub use reader::{Detection, Maturity, Reader};
pub use recording::{Calibration, ChannelInfo, Recording, RecordingInfo, SignalKind, check_read};
pub use sample::{MemoryOrder, SampleType};
pub use snippets::{MemoryWaveforms, SNIPPET_BLOCK, SnippetSeries, Waveforms};
pub use sorting::{Sorting, SortingFormat, detect_sorting};
pub use table::Table;
pub use templates::{DenseTemplates, TemplateAxisOrder};
