//! A `TimeIntervals` table in `/intervals` (`epochs`, `trials`, or one of the app's own): start
//! and stop in seconds of the session, optional ragged `tags`, and text columns of the app's own.
//! [`write_intervals`] adds it to (or replaces it in) an NWB Zarr store already written;
//! [`crate::nwb::read::intervals::read_interval_table`] reads it back.

use std::path::Path;

use serde_json::json;

use super::{column, typed};
use crate::nwb::backend::Backend;
use crate::nwb::backend::zarr::ZarrBackend;
use crate::{Error, Result};

pub use crate::nwb::read::intervals::IntervalTable;

/// Every column has a row per interval, and the name is one node.
fn check(t: &IntervalTable) -> Result<()> {
    let n = t.len();
    let bad = |what: &str| Err(Error::Unsupported(format!("intervals {}: {what} has not {n} rows", t.name)));
    if t.stop.len() != n {
        return bad("stop");
    }
    if !t.tags.is_empty() && t.tags.len() != n {
        return bad("tags");
    }
    if let Some((name, _)) = t.columns.iter().find(|(_, v)| v.len() != n) {
        return bad(name);
    }
    // Names the table or NWB already uses (pynwb shows a `name` column as the table's name)
    const RESERVED: &[&str] =
        &["name", "description", "colnames", "id", "start_time", "stop_time", "tags", "tags_index", "timeseries"];
    if let Some((name, _)) = t.columns.iter().find(|(c, _)| RESERVED.contains(&c.as_str()) || c.contains('/')) {
        return Err(Error::Unsupported(format!("intervals {}: {name:?} cannot be a column's name", t.name)));
    }
    if t.name.is_empty() || t.name.contains('/') {
        return Err(Error::Unsupported(format!("intervals: {:?} is not a table name", t.name)));
    }
    Ok(())
}

/// Writes `t` as `/intervals/<name>` of `b`.
pub fn write(b: &dyn Backend, t: &IntervalTable) -> Result<()> {
    check(t)?;
    let path = format!("/intervals/{}", t.name);
    let tagged = t.tags.iter().any(|row| !row.is_empty());
    let mut names = vec!["start_time".to_string(), "stop_time".to_string()];
    if tagged {
        names.push("tags".into());
    }
    names.extend(t.columns.iter().map(|(n, _)| n.clone()));
    let mut a = typed("core", "TimeIntervals");
    a.insert("description".into(), json!(t.description));
    a.insert("colnames".into(), json!(names));
    b.group(&path, a)?;
    let n = t.len() as u64;
    b.f64s(
        &format!("{path}/start_time"),
        &t.start,
        &[n],
        &["num_rows"],
        column("Start time of the interval, in seconds"),
    )?;
    b.f64s(
        &format!("{path}/stop_time"),
        &t.stop,
        &[n],
        &["num_rows"],
        column("Stop time of the interval, in seconds"),
    )?;
    if tagged {
        let flat: Vec<String> = t.tags.iter().flatten().cloned().collect();
        b.strings(&format!("{path}/tags"), &flat, "num_tags", column("User-defined tags for the interval"))?;
        let ends: Vec<u64> = t
            .tags
            .iter()
            .scan(0u64, |end, row| {
                *end += row.len() as u64;
                Some(*end)
            })
            .collect();
        let mut index = typed("hdmf-common", "VectorIndex");
        index.insert("description".into(), json!("Index for VectorData 'tags'"));
        index.insert("target".into(), json!({ "_REFERENCE": { "source": ".", "path": format!("{path}/tags") } }));
        b.u64s(&format!("{path}/tags_index"), &ends, "num_rows", index)?;
    }
    for (name, values) in &t.columns {
        b.strings(&format!("{path}/{name}"), values, "num_rows", column(name))?;
    }
    let ids: Vec<i64> = (0..n as i64).collect();
    b.i64s(&format!("{path}/id"), &ids, "num_rows", typed("hdmf-common", "ElementIdentifiers"))?;
    b.finish()
}

/// Adds `t` to the NWB Zarr store `nwb` as `/intervals/<name>`, replacing a table of that name.
/// Nothing else in the store is written.
pub fn write_intervals(nwb: &Path, t: &IntervalTable) -> Result<()> {
    check(t)?;
    let b = ZarrBackend::open(nwb, crate::nwb::backend::Compression::None)?;
    let intervals = nwb.join("intervals");
    if !intervals.join("zarr.json").is_file() {
        b.group("/intervals", Default::default())?;
    }
    let table = intervals.join(&t.name);
    if table.exists() {
        std::fs::remove_dir_all(&table).map_err(|e| Error::io(&table, e))?;
    }
    write(&b, t)
}
