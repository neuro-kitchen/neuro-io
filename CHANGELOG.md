# Changelog

All notable changes to neuro-io are written here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/). The release notes of a tag are its section here,
headed `## [x.y.z] - YYYY-MM-DD`.

## [0.0.7] - 2026-12-10

### Changed

- **NWB Zarr is written with zstd by default** (level 3) instead of gzip level 1:
  `NwbOptions::compression` (`Compression::{None, Gzip(level), Zstd(level)}`) replaces
  `NwbOptions::gzip`. zstd is about as small and decodes several times faster, so a viewer
  reading short windows stays quick. pynwb + hdmf-zarr read it. HDF5 output keeps gzip level 1
  (HDF5 readers have deflate built in, zstd only through a plugin); a wasm32 build writes gzip.

## [0.0.6] - 2026-12-10

### Added

- **`nwb::write_intervals`**: adds a `TimeIntervals` table (`epochs`, `trials`, or the app's
  own) to an NWB Zarr store already written, or replaces one of that name; nothing else in the
  store is written. Start and stop in seconds, NWB's ragged `tags`, and text columns of the
  app's own (names NWB or the table already use are refused). pynwb + hdmf-zarr read it back.
- **`nwb::read_interval_table`**: one `/intervals` table whole, with its tags and text columns.
- `ZarrBackend::open`: an existing store, to add nodes to.

## [0.0.5] - 2026-12-10

### Added

- **`raw` reader** (feature `raw`, in `readers`): a raw int16 time-major `.bin` with a JSON sidecar
  (`.meta` or `.json`: channels, sample_rate_hz, format, order, gain_uv, offset_uv, header_bytes,
  samples), as dsp-kitchen and Kilosort's test data write them; values kept as stored, their
  gains in volts, one electrode group and an electrode per channel (so NWB writes an
  ElectricalSeries). SpikeGLX's text `.meta` is never claimed. Other layouts are refused with
  what they are.
- **`examples/raw_to_nwb`**: a raw `.bin` to an NWB Zarr store with neuro-io's writer (45 s,
  385 channels: 4.4 s; values read back equal to the `.bin`).

### Changed

- `BinRecording` (flat int16 time-major, memory-mapped) moves from `spikeglx` to `flat`, shared by
  both readers; `spikeglx::bin::BinRecording` stays as a re-export.

### Fixed

- Dependencies: serde_json 1.0.157 (RUSTSEC-2026-0649, -0650), serde 1.0.230 (1.0.229 yanked).

## [0.0.4] - 2026-12-03

### Added

- `PhyFolder::read_files`, `is_phy_files` and `reads_file`: a Phy / Kilosort folder read from its
  files in memory, as a browser page picks them; `PhyParams::parse` for the text of a `params.py`.

## [0.0.3] - 2026-12-02

### Added

- `Recording::read_rescaled`: `read` with a per-channel `(scale, offset)` on top, for units other
  than the recording's (volts to microvolts, arbitrary units to a unit assigned at run time).
  The default reads, then maps; SpikeGLX, Open Ephys (binary) and Blackrock NSx compose the two
  scalings and decode once.
- `codec::deinterleave_into` and `codec::deinterleave_stored`: time-major frames to channel-major
  rows, 16 channels per pass over a 256 KiB block; every sample type, decoded or stored bytes.

### Changed

- SpikeGLX `.bin`, Open Ephys binary and Blackrock NSx reads decode through
  `deinterleave_into` and read stored bytes through `deinterleave_stored`.

## [0.0.2] - 2026-12-01

### Added

- `nwb-read`: reading NWB stores in Zarr (acquisition series, `/units`, `/intervals`) without the
  writer, also on `wasm32-unknown-unknown`; CI checks the browser build with `nwb-read`, `phy`
  and `spikeglx`.

### Changed

- `nwb` is `nwb-read` plus the writer (planning, the backends, integrity, validation); the
  writer's code is in `nwb::writer`, re-exported as before.

## [0.0.1] - 2026-12-01

### Added

- The repository: a Cargo workspace, licences, CI (fmt, clippy, tests, packaging), cargo-deny and
  the release workflow.
- One crate, `neuro-io`, with no default features: the model from neuro-convert's nc-core and
  nc-base (`Recording`, `Dataset` (nc-core's `Session`, with `DatasetMetadata`), `Reader`, events, snippets, electrodes, metadata, provenance,
  validation, the `testkit` conformance checks; errors, sample types, decoding, memory maps),
  plus `Recording::chunk_samples`, the `Sorting` type with `SortingFormat` / `detect_sorting`,
  `.npy`, dense templates and probe geometry from dsp-kitchen.
- Vendor readers from neuro-convert, a feature each: `blackrock`, `intan`, `neuralynx`,
  `openephys`, `spikeglx` (with mtscomp `.cbin` from dsp-kitchen), `tdt`; `readers` for all.
- `zarr`: Zarr v3 helpers and `.sorting.zarr` (from dsp-kitchen).
- `nwb`: the NWB 2.11 writer and the user metadata file (from neuro-convert), and the NWB-zarr
  reader for series, `/units` and `/intervals` (from dsp-kitchen), which now reports values in
  the series' unit (volts), not µV; `nwb-hdf5` / `nwb-hdf5-static` for HDF5.
- `spikeglx` opens runs whose streams are mtscomp-compressed (`.cbin` + `.ch`) like `.bin` streams:
  scaling and probe from the `.meta`; sync edges and TTL lines are not extracted from them.
- `zarr` reads and writes the compressors pynwb / zarr-python stores use: gzip everywhere, and on
  native targets zstd, blosc (lz4, zstd, zlib) and bz2 (C libraries; a wasm32 build has gzip).
- `phy`: Phy / Kilosort 1–4 folders (from dsp-kitchen).
- `to_sorting()` on `PhyFolder`, `SortingZarr` and `NwbUnitsTable`.
- CI lints and tests with every feature and with none.
- NOTICE.md: the formats and reference readers the code follows.
