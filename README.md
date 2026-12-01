# neuro-io

Electrophysiology file formats for [neuro-kitchen](https://github.com/neuro-kitchen), without
analysis: vendor readers, NWB and Zarr stores, and spike-sorting files, all speaking one model.
It is the lowest layer of the projects: kitchen, dsp-kitchen and neuro-convert read and write
recordings through it, and it depends on none of them (no GPU or compute stack: plain `Vec`s).

**Status: 0.0.1, moved in from neuro-convert and dsp-kitchen; not on crates.io yet.**

## One crate, a feature per format

`neuro-io` with no features is the model (`Recording`: channels, rate, scaling, a sample range at
a time; `Session`: recordings, events, snippets, electrodes, metadata, provenance; `Reader`;
`Sorting`) and its primitives (errors, sample types, decoding, memory maps, `.npy`, probe
geometry), on three small dependencies. Each format is a module behind its feature:

| Feature | Module |
| --- | --- |
| `zarr` | Zarr v3 groups and arrays in the hdmf-zarr convention; sortings as `.sorting.zarr`. Codecs: gzip; on native targets also zstd, blosc (lz4 / zstd / zlib) and bz2 |
| `nwb` | NWB 2.11: the writer (Zarr v3) and the NWB-zarr reader (series, `/units`, `/intervals`); implies `zarr` |
| `nwb-hdf5` | NWB on HDF5 (`.nwb`) with the system HDF5; `nwb-hdf5-static` builds HDF5 from source |
| `phy` | Phy and Kilosort 1–4 sorting folders |
| `blackrock` | Blackrock NSx / NEV (spec 2.1 – 3.0, PTP) |
| `intan` | Intan RHD / RHS |
| `neuralynx` | Neuralynx `.ncs`, `.nse`, `.ntt`, `.nev` |
| `openephys` | Open Ephys binary (GUI 0.4 – 0.6+) and legacy `.continuous` |
| `spikeglx` | SpikeGLX imec / NI-DAQ / OneBox runs, and mtscomp `.cbin` (IBL) |
| `tdt` | TDT blocks (Synapse / OpenEx) |
| `readers`, `full` | every vendor reader; everything but HDF5 |

```rust,ignore
use neuro_io::{OpenOptions, Reader, Recording};

// neuro-io = { version = "0.0.1", features = ["spikeglx"] }
let session = neuro_io::spikeglx::SpikeGlx.open("run_g0".as_ref(), &OpenOptions::default())?;
let ap = session.recording("imec0.ap").unwrap();
let mut out = vec![0.0f32; 2 * 30_000];
ap.read(&[0, 1], 0..30_000, &mut out)?; // channel-major, volts
```

Tests that need real recordings are ignored by default; run them with
`NC_DATA_DIR=<data> cargo test --all-features -- --ignored` (datasets are never committed).

Releases go in dependency order: neuro-io, then kitchen, dsp-kitchen and neuro-convert.

## License

MIT or Apache-2.0, at your option. Credits for the formats and reference readers are in
[NOTICE.md](NOTICE.md).
