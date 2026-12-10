//! Reading NWB stores in Zarr v3 (hdmf-zarr layout): what [`crate::nwb::write()`] writes, and stores
//! from pynwb / hdmf-zarr with the codecs this build has (gzip).

pub mod acquisition;
pub mod intervals;
pub mod units;

pub use acquisition::{NwbZarrRecording, SeriesEntry, is_nwb_zarr, list_series, list_series_in};
pub use intervals::{IntervalTable, NwbInterval, read_interval_table, read_intervals};
pub use units::{NwbUnitsTable, infer_nwb_sample_rate};
