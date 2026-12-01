//! Zarr v3 groups and arrays (`zarrs`) shared by the Zarr-based formats, and
//! sortings as `.sorting.zarr` stores ([`sorting_zarr`]).
//!
//! Groups and arrays live in a folder on disk, or are read from any store (`*_in`: the files a browser page picked, held in memory).
//!
//! Writes arrays with `_DTYPE` and `_ARRAY_DIMENSIONS` attributes (the hdmf-zarr convention), and
//! [`read_array`] falls back to legacy `<node>.npy` files when reading older directories. In a
//! browser page there is no file system: [`open_store`] (and what opens folders through it) says
//! so.

use std::path::Path;
use std::sync::Arc;

use crate::{Error, Result};
use serde_json::{Map, Value, json};
use zarrs::array::{Array, ArrayBuilder, DataType, data_type};
use zarrs::group::GroupBuilder;
use zarrs::storage::{ReadableStorageTraits, ReadableWritableListableStorage};

use crate::npy::{NpyArray, NpyElement, read_npy};

pub mod sorting_zarr;
pub use sorting_zarr::{SORTING_ZARR_FORMAT, SortingZarr, SortingZarrManifest, SortingZarrUnit};

/// The crate's version (`neuro-io`, from its `Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn zarr_err(path: &Path, context: &str, err: impl std::fmt::Display) -> Error {
    Error::format("zarr", format!("{} ({context}): {err}", path.display()))
}

/// Opens the Zarr v3 filesystem store at `dir`.
#[cfg(not(target_family = "wasm"))]
pub fn open_store(dir: &Path) -> Result<ReadableWritableListableStorage> {
    let store = zarrs::filesystem::FilesystemStore::new(dir).map_err(|e| zarr_err(dir, "open store", e))?;
    Ok(Arc::new(store))
}

/// A browser page has no file system: folders are read from the files it picked ([`read_array_in`]).
#[cfg(target_family = "wasm")]
pub fn open_store(dir: &Path) -> Result<ReadableWritableListableStorage> {
    Err(zarr_err(dir, "open store", "a browser page has no file system"))
}

/// Opens a read-write Zarr v3 filesystem store at `dir`, creating directories if needed.
pub fn open_rw_store(dir: &Path) -> Result<ReadableWritableListableStorage> {
    std::fs::create_dir_all(dir).map_err(|e| zarr_err(dir, "mkdir", e))?;
    open_store(dir)
}

/// Every element of the array at `path` in `store`; `None` when it is missing or unreadable as `T`.
pub fn read_all<T: zarrs::array::ElementOwned>(store: &Arc<dyn ReadableStorageTraits>, path: &str) -> Option<Vec<T>> {
    let a = Array::open(store.clone(), path).ok()?;
    a.retrieve_array_subset::<Vec<T>>(&a.subset_all()).ok()
}

/// Writes a Zarr v3 group at `node_path` (e.g. `"/"`, `"/units"`, `"/spikes"`) with `attributes`.
pub fn write_group(
    store: &ReadableWritableListableStorage,
    dir: &Path,
    node_path: &str,
    attributes: Map<String, Value>,
) -> Result<()> {
    let mut group = GroupBuilder::new().build(store.clone(), node_path).map_err(|e| zarr_err(dir, node_path, e))?;
    *group.attributes_mut() = attributes;
    group.store_metadata().map_err(|e| zarr_err(dir, node_path, e))
}

/// Reads the `zarr.json` document of `node_path` (e.g. `""` or `"/units/spike_times"`).
pub fn read_node_json(dir: &Path, node_path: &str) -> Option<Value> {
    let rel = node_path.trim_start_matches('/');
    let json_path = if rel.is_empty() { dir.join("zarr.json") } else { dir.join(rel).join("zarr.json") };
    let text = std::fs::read_to_string(json_path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Reads the `attributes` object from `<node_path>/zarr.json`.
pub fn read_node_attributes(dir: &Path, node_path: &str) -> Option<Map<String, Value>> {
    read_node_json(dir, node_path)?.get("attributes")?.as_object().cloned()
}

/// Returns `true` if `node_path` exists in `dir` as either a Zarr v3 array (`<node>/zarr.json`)
/// or a legacy `.npy` file (`<node>.npy`).
pub fn has_array(dir: &Path, node_path: &str) -> bool {
    let rel = node_path.trim_start_matches('/');
    dir.join(rel).join("zarr.json").is_file() || dir.join(format!("{rel}.npy")).is_file()
}

#[allow(clippy::too_many_arguments)]
fn build_and_store<T: zarrs::array::Element + Copy>(
    store: &ReadableWritableListableStorage,
    dir: &Path,
    node_path: &str,
    shape: &[usize],
    dtype: DataType,
    fill: zarrs::array::FillValue,
    dtype_attr: &str,
    dims: &[&str],
    mut attrs: Map<String, Value>,
    data: &[T],
) -> Result<()> {
    let expected: usize = shape.iter().product();
    if expected != data.len() {
        return Err(Error::format(
            "zarr",
            format!("{}:{node_path}: {} values do not match shape {shape:?}", dir.display(), data.len()),
        ));
    }
    attrs.insert("_DTYPE".into(), json!(dtype_attr));
    if !dims.is_empty() {
        attrs.insert("_ARRAY_DIMENSIONS".into(), json!(dims));
    }
    let z_shape: Vec<u64> = shape.iter().map(|&s| s as u64).collect();
    let z_chunks: Vec<u64> = shape.iter().map(|&s| (s as u64).max(1)).collect();
    let mut builder = ArrayBuilder::new(z_shape, z_chunks, dtype, fill);
    builder.attributes(attrs);
    if !dims.is_empty() {
        builder.dimension_names(dims.iter().copied().map(Some).collect::<Vec<_>>().into());
    }
    let array = builder.build(store.clone(), node_path).map_err(|e| zarr_err(dir, node_path, e))?;
    array.store_metadata().map_err(|e| zarr_err(dir, node_path, e))?;
    if !data.is_empty() {
        array.store_array_subset(&array.subset_all(), data).map_err(|e| zarr_err(dir, node_path, e))?;
    }
    Ok(())
}

pub fn write_array_u64(
    store: &ReadableWritableListableStorage,
    dir: &Path,
    node_path: &str,
    data: &[u64],
    shape: &[usize],
    dims: &[&str],
    attrs: Map<String, Value>,
) -> Result<()> {
    build_and_store(
        store,
        dir,
        node_path,
        shape,
        data_type::uint64(),
        zarrs::array::FillValue::from(0u64),
        "uint64",
        dims,
        attrs,
        data,
    )
}

pub fn write_array_i64(
    store: &ReadableWritableListableStorage,
    dir: &Path,
    node_path: &str,
    data: &[i64],
    shape: &[usize],
    dims: &[&str],
    attrs: Map<String, Value>,
) -> Result<()> {
    build_and_store(
        store,
        dir,
        node_path,
        shape,
        data_type::int64(),
        zarrs::array::FillValue::from(0i64),
        "int64",
        dims,
        attrs,
        data,
    )
}

pub fn write_array_i32(
    store: &ReadableWritableListableStorage,
    dir: &Path,
    node_path: &str,
    data: &[i32],
    shape: &[usize],
    dims: &[&str],
    attrs: Map<String, Value>,
) -> Result<()> {
    build_and_store(
        store,
        dir,
        node_path,
        shape,
        data_type::int32(),
        zarrs::array::FillValue::from(0i32),
        "int32",
        dims,
        attrs,
        data,
    )
}

pub fn write_array_f32(
    store: &ReadableWritableListableStorage,
    dir: &Path,
    node_path: &str,
    data: &[f32],
    shape: &[usize],
    dims: &[&str],
    attrs: Map<String, Value>,
) -> Result<()> {
    build_and_store(
        store,
        dir,
        node_path,
        shape,
        data_type::float32(),
        zarrs::array::FillValue::from(0.0f32),
        "float32",
        dims,
        attrs,
        data,
    )
}

/// Writes strings (`data_type` `string`, variable-length UTF-8): NWB's text fields. `shape` `[]`
/// is a scalar (one value).
pub fn write_array_str(
    store: &ReadableWritableListableStorage,
    dir: &Path,
    node_path: &str,
    data: &[&str],
    shape: &[usize],
    attrs: Map<String, Value>,
) -> Result<()> {
    build_and_store(
        store,
        dir,
        node_path,
        shape,
        data_type::string(),
        zarrs::array::FillValue::from(""),
        "str",
        &[],
        attrs,
        data,
    )
}

pub fn write_array_f64(
    store: &ReadableWritableListableStorage,
    dir: &Path,
    node_path: &str,
    data: &[f64],
    shape: &[usize],
    dims: &[&str],
    attrs: Map<String, Value>,
) -> Result<()> {
    build_and_store(
        store,
        dir,
        node_path,
        shape,
        data_type::float64(),
        zarrs::array::FillValue::from(0.0f64),
        "float64",
        dims,
        attrs,
        data,
    )
}

/// Reads a Zarr v3 array at `node_path` (or legacy `<node_path>.npy`), converting elements to `T`.
pub fn read_array<T: NpyElement>(dir: &Path, node_path: &str) -> Result<NpyArray<T>> {
    let rel = node_path.trim_start_matches('/');
    let zarr_meta_path = dir.join(rel).join("zarr.json");
    if zarr_meta_path.is_file() {
        let store: Arc<dyn ReadableStorageTraits> = open_store(dir)?;
        return read_array_in(&store, dir, node_path);
    }

    let npy_path = dir.join(format!("{rel}.npy"));
    if npy_path.is_file() {
        return read_npy::<T>(&npy_path);
    }

    Err(Error::format("zarr", format!("{}: missing Zarr array or .npy file for '{node_path}'", dir.display())))
}

/// The `zarr.json` document of `node_path` in `store`.
pub fn read_node_json_in(store: &Arc<dyn ReadableStorageTraits>, node_path: &str) -> Option<Value> {
    let rel = node_path.trim_matches('/');
    let key = if rel.is_empty() { "zarr.json".to_string() } else { format!("{rel}/zarr.json") };
    let bytes = store.get(&zarrs::storage::StoreKey::new(key).ok()?).ok()??;
    serde_json::from_slice(&bytes).ok()
}

/// Whether `store` holds an array at `node_path`.
pub fn has_array_in(store: &Arc<dyn ReadableStorageTraits>, node_path: &str) -> bool {
    read_node_json_in(store, node_path).is_some_and(|m| m.get("node_type").and_then(Value::as_str) == Some("array"))
}

/// The array at `node_path` of `store` (named `label` in errors), converted to `T`.
pub fn read_array_in<T: NpyElement>(
    store: &Arc<dyn ReadableStorageTraits>,
    label: &Path,
    node_path: &str,
) -> Result<NpyArray<T>> {
    let dir = label;
    {
        let meta = read_node_json_in(store, node_path)
            .ok_or_else(|| Error::format("zarr", format!("{}:{node_path}: invalid zarr.json", dir.display())))?;
        let dtype_str = meta.get("data_type").and_then(Value::as_str).unwrap_or("float32");
        let store = store.clone();
        let z_path = if node_path.starts_with('/') { node_path.to_string() } else { format!("/{node_path}") };
        let array = Array::open(store, &z_path).map_err(|e| zarr_err(dir, &z_path, e))?;
        let shape: Vec<usize> = array.shape().iter().map(|&d| d as usize).collect();
        let total: usize = shape.iter().product();
        if total == 0 {
            return Ok(NpyArray { data: Vec::new(), shape });
        }
        let sub = array.subset_all();
        let rd = |e: zarrs::array::ArrayError| zarr_err(dir, &z_path, e);
        let data: Vec<T> = match dtype_str {
            "uint8" | "bool" => array
                .retrieve_array_subset::<Vec<u8>>(&sub)
                .map_err(rd)?
                .into_iter()
                .map(|v| T::from_u64(v as u64))
                .collect(),
            "uint16" => array
                .retrieve_array_subset::<Vec<u16>>(&sub)
                .map_err(rd)?
                .into_iter()
                .map(|v| T::from_u64(v as u64))
                .collect(),
            "uint32" => array
                .retrieve_array_subset::<Vec<u32>>(&sub)
                .map_err(rd)?
                .into_iter()
                .map(|v| T::from_u64(v as u64))
                .collect(),
            "uint64" => {
                array.retrieve_array_subset::<Vec<u64>>(&sub).map_err(rd)?.into_iter().map(T::from_u64).collect()
            }
            "int8" => array
                .retrieve_array_subset::<Vec<i8>>(&sub)
                .map_err(rd)?
                .into_iter()
                .map(|v| T::from_i64(v as i64))
                .collect(),
            "int16" => array
                .retrieve_array_subset::<Vec<i16>>(&sub)
                .map_err(rd)?
                .into_iter()
                .map(|v| T::from_i64(v as i64))
                .collect(),
            "int32" => array
                .retrieve_array_subset::<Vec<i32>>(&sub)
                .map_err(rd)?
                .into_iter()
                .map(|v| T::from_i64(v as i64))
                .collect(),
            "int64" => {
                array.retrieve_array_subset::<Vec<i64>>(&sub).map_err(rd)?.into_iter().map(T::from_i64).collect()
            }
            "float32" => array
                .retrieve_array_subset::<Vec<f32>>(&sub)
                .map_err(rd)?
                .into_iter()
                .map(|v| T::from_f64(v as f64))
                .collect(),
            "float64" => {
                array.retrieve_array_subset::<Vec<f64>>(&sub).map_err(rd)?.into_iter().map(T::from_f64).collect()
            }
            other => {
                return Err(Error::format(
                    "zarr",
                    format!("{}:{z_path}: unsupported Zarr data_type '{other}'", dir.display()),
                ));
            }
        };
        Ok(NpyArray { data, shape })
    }
}

/// The array at `node_path` of `store` when it has one and it reads as `T`.
pub fn read_optional_array_in<T: NpyElement>(
    store: &Arc<dyn ReadableStorageTraits>,
    label: &Path,
    node_path: &str,
) -> Option<NpyArray<T>> {
    has_array_in(store, node_path).then(|| read_array_in::<T>(store, label, node_path).ok()).flatten()
}

/// Reads an optional array from `dir` at `node_path`.
pub fn read_optional_array<T: NpyElement>(dir: &Path, node_path: &str) -> Option<NpyArray<T>> {
    has_array(dir, node_path).then(|| read_array::<T>(dir, node_path).ok()).flatten()
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use zarrs::array::codec::api::BytesToBytesCodecTraits;
    use zarrs::array::codec::bytes_to_bytes::blosc::{BloscCodec, BloscCodecConfiguration};
    use zarrs::array::codec::bytes_to_bytes::bz2::{Bz2Codec, Bz2CodecConfiguration};
    use zarrs::array::codec::bytes_to_bytes::gzip::GzipCodec;
    use zarrs::array::codec::bytes_to_bytes::zstd::{ZstdCodec, ZstdCodecConfiguration};

    /// The compressors pynwb / hdmf-zarr and zarr-python write, as they configure them.
    fn codecs() -> Vec<(&'static str, Arc<dyn BytesToBytesCodecTraits>)> {
        let blosc = |cname: &str| -> Arc<dyn BytesToBytesCodecTraits> {
            let c: BloscCodecConfiguration = serde_json::from_value(
                json!({ "cname": cname, "clevel": 5, "shuffle": "shuffle", "typesize": 2, "blocksize": 0 }),
            )
            .unwrap();
            Arc::new(BloscCodec::new_with_configuration(&c).unwrap())
        };
        let zstd: ZstdCodecConfiguration = serde_json::from_value(json!({ "level": 3, "checksum": false })).unwrap();
        let bz2: Bz2CodecConfiguration = serde_json::from_value(json!({ "level": 5 })).unwrap();
        vec![
            ("gzip", Arc::new(GzipCodec::new(1).unwrap())),
            ("zstd", Arc::new(ZstdCodec::new_with_configuration(&zstd).unwrap())),
            ("blosc-lz4", blosc("lz4")),
            ("blosc-zstd", blosc("zstd")),
            ("blosc-zlib", blosc("zlib")),
            ("bz2", Arc::new(Bz2Codec::new_with_configuration(&bz2).unwrap())),
        ]
    }

    #[test]
    fn reads_every_codec() {
        let dir = std::env::temp_dir().join(format!("neuro_io_zarr_codecs_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = open_rw_store(&dir).unwrap();
        write_group(&store, &dir, "/", Map::new()).unwrap();
        // [time, channel] int16, chunked so several chunks are decoded
        let data: Vec<i16> = (0..400).map(|v| (v * 37 % 2000 - 1000) as i16).collect();
        for (name, codec) in codecs() {
            let path = format!("/{name}");
            let mut b = ArrayBuilder::new(vec![100u64, 4], vec![30u64, 4], data_type::int16(), 0i16);
            b.bytes_to_bytes_codecs(vec![codec]);
            let a = b.build(store.clone(), &path).unwrap();
            a.store_metadata().unwrap();
            a.store_array_subset(&a.subset_all(), data.clone()).unwrap();
            let meta = read_node_json(&dir, &path).unwrap();
            let written =
                meta["codecs"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap_or("")).collect::<Vec<_>>();
            // bz2 is named as zarr-python names it, `numcodecs.bz2`
            let family = name.split('-').next().unwrap();
            assert!(written.iter().any(|w| w.trim_start_matches("numcodecs.") == family), "{name}: codecs {written:?}");
            let back = read_array::<i16>(&dir, &path).unwrap();
            assert_eq!((back.shape, back.data), (vec![100, 4], data.clone()), "{name}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
