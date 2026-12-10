//! Neurodata Without Borders (NWB 2.11), written and read.
//!
//! Writing: [`mapping::resolve`] turns a [`Dataset`] plus the user's metadata file
//! ([`MetadataFile`]) into an [`NwbPlan`]; [`write()`] writes that plan through a storage
//! [`backend`] (Zarr or HDF5), streaming continuous data in parallel chunks. Nothing here knows
//! which reader produced the session.
//!
//! Reading ([`read`]): NWB stores in Zarr v3 (hdmf-zarr layout): continuous `/acquisition` series
//! as [`NwbZarrRecording`], the `/units` table ([`NwbUnitsTable`]) and `/intervals`.

#![warn(missing_docs)]
// Moved from neuro-convert as written; newer clippy style lints are left for a later pass
#![allow(clippy::collapsible_if, clippy::too_many_arguments, clippy::type_complexity)]
// zarrs takes subsets as arrays of ranges (`&[range.clone()]`), not slices
#![allow(clippy::cloned_ref_to_slice_refs)]

/// The crate's version (`neuro-io`, from its `Cargo.toml`): recorded in every conversion's
/// provenance and report, so a problem in a file can be traced to the code that wrote it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// [`VERSION`].
pub fn version() -> &'static str {
    VERSION
}

#[cfg(feature = "nwb")]
pub mod apply;
#[cfg(feature = "nwb")]
pub mod backend;
#[cfg(feature = "nwb")]
pub mod integrity;
#[cfg(feature = "nwb")]
pub mod mapping;
#[cfg(feature = "nwb")]
pub mod metadata_file;
pub mod read;
#[cfg(feature = "nwb")]
pub mod schema;
#[cfg(feature = "nwb")]
pub mod types;
#[cfg(feature = "nwb")]
pub mod validate;
/// Writing (feature `nwb`): planning, the backends, integrity.
#[cfg(feature = "nwb")]
mod writer;

#[cfg(feature = "nwb")]
pub use backend::{Compression, Format, HDF5};
#[cfg(feature = "nwb")]
pub use integrity::{Digests, VerifyLevel};
#[cfg(feature = "nwb")]
pub use mapping::{NwbPlan, resolve};
#[cfg(feature = "nwb")]
pub use metadata_file::{
    ElectrodeGroupSpec, ImpedanceSpec, ItemKind, ItemSpec, MetadataFile, SnippetSpec, StreamSpec, StreamType,
};
pub use read::{
    IntervalTable, NwbInterval, NwbUnitsTable, NwbZarrRecording, SeriesEntry, infer_nwb_sample_rate, is_nwb_zarr,
    list_series, read_interval_table, read_intervals,
};
#[cfg(feature = "nwb")]
pub use types::intervals::write_intervals;
#[cfg(feature = "nwb")]
pub use writer::*;
