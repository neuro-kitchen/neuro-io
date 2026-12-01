# neuro-io

Electrophysiology recording formats for [neuro-kitchen](https://github.com/neuro-kitchen): one
`Recording` API that every reader and writer speaks, the vendor readers, and the Zarr and NWB
stores. It is the lowest layer of the projects: kitchen, dsp-kitchen and neuro-convert read and
write recordings through it.

**Status: in design.** The API is not written yet; nothing here is usable.

## Planned crates

| Crate | What it is |
| --- | --- |
| `neuro-io` | The `Recording` API: channels, sample rate, units, reading a range of samples, metadata. No dependencies. |
| `neuro-io-zarr` | The standard store, in the NWB-zarr layout. |
| `neuro-io-nwb` | The NWB writer. |
| vendor readers | Blackrock, Neuralynx, Open Ephys, Intan, SpikeGLX and others, moved from [neuro-convert](https://github.com/neuro-kitchen/neuro-convert). |

Releases go in dependency order: neuro-io, then kitchen, dsp-kitchen and neuro-convert.

## License

MIT or Apache-2.0, at your option.
