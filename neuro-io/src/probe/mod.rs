//! Probe geometry as files record it (SpikeGLX `snsGeomMap`, Phy `channel_positions.npy`, the
//! `probe` attribute of `.sorting.zarr` and NWB `/units`): sites with positions in µm, shanks and
//! channel ids. Plain data: presets, neighbourhoods and probeinterface files are not here.

pub mod sensor;
pub mod site;

pub use sensor::SensorLayout;
pub use site::{Position3D, SensorSite};
