# Notice

neuro-io is distributed under MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`). Its code was
written for neuro-kitchen and moved here from neuro-convert (the readers, the model, the NWB
writer) and dsp-kitchen (mtscomp, the NWB-zarr reader, Phy, `.sorting.zarr`, `.npy`, probe
geometry); no third-party code is copied into it.

## File formats and reference readers

The readers reimplement published file layouts. They follow, and are tested against, these
projects; no code of theirs is included:

| Project | Licence | What neuro-io follows |
| --- | --- | --- |
| [neo](https://github.com/NeuralEnsemble/python-neo) | BSD-3-Clause | segments and gaps (Blackrock, Neuralynx `NcsSectionsFactory`, Open Ephys legacy), stream grouping, scaling conventions, `IntanRawIO` field order |
| Intan RHD / RHS readers (`importrhdutilities.py`, `importrhsutilities.py`) | Intan Technologies, free download | header field order, scaling |
| [tdt](https://pypi.org/project/tdt/) (TDT's Python reader) | as published by TDT | block layout; the real-data test compares against it |
| [SpikeGLX](https://billkarsh.github.io/SpikeGLX/) metadata guide and `readSGLX.py` | as published with SpikeGLX | `.meta` keys, gains, geometry maps |
| [mtscomp](https://github.com/int-brain-lab/mtscomp) | BSD-3-Clause | `.cbin` / `.ch` chunk layout and differencing |
| [phy](https://github.com/cortex-lab/phy), [Kilosort](https://github.com/MouseLand/Kilosort) | BSD-3-Clause, GPL-3.0 | sorting folder layout only (file names, array shapes, `params.py`) |
| [hdmf-zarr](https://github.com/hdmf-dev/hdmf-zarr), [pynwb](https://github.com/NeurodataWithoutBorders/pynwb) | BSD-3-Clause-LBNL | the NWB-in-Zarr layout written and read |
| [probeinterface](https://github.com/SpikeInterface/probeinterface) | MIT | probe positions in tests |

## Vendored files

`neuro-io/specs/`: the NWB 2.11.0, hdmf-common 1.10.0 and hdmf-experimental 0.6.0 schemas
(BSD-3-Clause-LBNL), embedded in every NWB file written. Sources in
`neuro-io/specs/NOTICE.md`.

## Compression libraries linked on native targets

With the `zarr` feature, native builds link these codec libraries (through zarrs; the browser
build uses gzip only). Their licences travel with any binary that includes them:

| Library | Licence | For |
| --- | --- | --- |
| bzip2 (via [libbz2-rs-sys](https://github.com/trifectatechfoundation/libbzip2-rs)) | bzip2-1.0.6 (BSD-style: keep the notice, mark changed versions, no endorsement) | `numcodecs.bz2` |
| [zstd](https://github.com/facebook/zstd) | BSD-3-Clause | zstd, blosc-zstd |
| [c-blosc](https://github.com/Blosc/c-blosc) (with lz4, zlib) | BSD-3-Clause (lz4: BSD-2-Clause, zlib: Zlib) | blosc |
