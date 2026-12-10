//! NWB `/intervals` tables in a `.nwb.zarr` store (hdmf-zarr layout): `epochs`, `trials` and any
//! other `TimeIntervals` table, each with `start_time` and `stop_time` columns in seconds of the
//! session. Text columns (`tags`, ragged) are not read: an interval is named after its table and
//! row. [`read_interval_table`] reads one table whole: its tags and text columns too.

use std::path::Path;

use crate::Result;
use crate::zarr::{has_array, read_all, read_array, read_node_attributes};

/// One `TimeIntervals` table, a row per interval.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IntervalTable {
    /// Its name in `/intervals` (`epochs`, `trials`, …).
    pub name: String,
    /// What the table holds.
    pub description: String,
    /// Seconds of the session.
    pub start: Vec<f64>,
    /// Seconds of the session.
    pub stop: Vec<f64>,
    /// Each row's tags (NWB's ragged `tags` column; written only when some row has one).
    pub tags: Vec<Vec<String>>,
    /// Text columns of the app's own, `(name, a value per row)`; not `name`, `description`, `id` or
    /// NWB's own columns.
    pub columns: Vec<(String, Vec<String>)>,
}

impl IntervalTable {
    /// Rows.
    pub fn len(&self) -> usize {
        self.start.len()
    }

    /// No rows.
    pub fn is_empty(&self) -> bool {
        self.start.is_empty()
    }
}

/// One row of an intervals table.
#[derive(Debug, Clone, PartialEq)]
#[allow(missing_docs)]
pub struct NwbInterval {
    /// The table it comes from (`epochs`, `trials`, …).
    pub table: String,
    /// Its row in the table.
    pub row: usize,
    /// Seconds of the session.
    pub start_sec: f64,
    pub stop_sec: f64,
}

/// Every interval of the store's `/intervals` tables (tables in name order, rows in order);
/// none when it has no `/intervals`. Rows whose stop is not after their start are left out.
pub fn read_intervals(nwb: &Path) -> Result<Vec<NwbInterval>> {
    let dir = nwb.join("intervals");
    let Ok(entries) = std::fs::read_dir(&dir) else { return Ok(Vec::new()) };
    let mut tables: Vec<String> = entries
        .filter_map(std::result::Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    tables.sort();
    let mut out = Vec::new();
    for table in tables {
        let (start, stop) = (format!("/intervals/{table}/start_time"), format!("/intervals/{table}/stop_time"));
        if !has_array(nwb, &start) || !has_array(nwb, &stop) {
            continue;
        }
        let (a, b) = (read_array::<f64>(nwb, &start)?.data, read_array::<f64>(nwb, &stop)?.data);
        out.extend(
            a.iter()
                .zip(&b)
                .enumerate()
                .filter(|(_, (s, e))| e > s)
                .map(|(row, (&start_sec, &stop_sec))| NwbInterval { table: table.clone(), row, start_sec, stop_sec }),
        );
    }
    Ok(out)
}

/// Table `name` of the store's `/intervals`, whole: start and stop, tags (NWB's ragged `tags`
/// column), and every other text column it lists. `None` when the store has no such table.
pub fn read_interval_table(nwb: &Path, name: &str) -> Result<Option<IntervalTable>> {
    let path = format!("/intervals/{name}");
    let (start, stop) = (format!("{path}/start_time"), format!("{path}/stop_time"));
    if !has_array(nwb, &start) || !has_array(nwb, &stop) {
        return Ok(None);
    }
    let attrs = read_node_attributes(nwb, &path).unwrap_or_default();
    let store: std::sync::Arc<dyn zarrs::storage::ReadableStorageTraits> = crate::zarr::open_store(nwb)?;
    let mut t = IntervalTable {
        name: name.into(),
        description: attrs.get("description").and_then(|d| d.as_str()).unwrap_or_default().into(),
        start: read_array::<f64>(nwb, &start)?.data,
        stop: read_array::<f64>(nwb, &stop)?.data,
        ..Default::default()
    };
    let n = t.start.len();
    if let (Some(flat), Some(ends)) =
        (read_all::<String>(&store, &format!("{path}/tags")), read_all::<u64>(&store, &format!("{path}/tags_index")))
    {
        let mut at = 0usize;
        t.tags = ends
            .iter()
            .map(|&end| {
                let end = (end as usize).min(flat.len()).max(at);
                let row = flat[at..end].to_vec();
                at = end;
                row
            })
            .collect();
        t.tags.resize(n, Vec::new());
    }
    let listed: Vec<String> = attrs
        .get("colnames")
        .and_then(|c| c.as_array())
        .map(|c| c.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default();
    for col in listed.into_iter().filter(|c| !matches!(c.as_str(), "start_time" | "stop_time" | "tags")) {
        if let Some(values) = read_all::<String>(&store, &format!("{path}/{col}")).filter(|v| v.len() == n) {
            t.columns.push((col, values));
        }
    }
    Ok(Some(t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::zarr::{open_rw_store, write_array_f64, write_group};
    use serde_json::{Map, json};

    #[test]
    fn epochs_and_trials_tables_are_read() {
        let dir = std::env::temp_dir().join(format!("neuro_io_nwb_intervals_{}.nwb.zarr", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = open_rw_store(&dir).unwrap();
        let mut root = Map::new();
        root.insert("neurodata_type".into(), json!("NWBFile"));
        write_group(&store, &dir, "/", root).unwrap();
        write_group(&store, &dir, "/intervals", Map::new()).unwrap();
        for (table, start, stop) in [("trials", vec![1.0, 3.0], vec![2.0, 3.0]), ("epochs", vec![0.0], vec![10.0])] {
            write_group(&store, &dir, &format!("/intervals/{table}"), Map::new()).unwrap();
            let n = [start.len()];
            write_array_f64(&store, &dir, &format!("/intervals/{table}/start_time"), &start, &n, &["rows"], Map::new())
                .unwrap();
            write_array_f64(&store, &dir, &format!("/intervals/{table}/stop_time"), &stop, &n, &["rows"], Map::new())
                .unwrap();
        }
        let got = read_intervals(&dir).unwrap();
        let rows: Vec<_> = got.iter().map(|i| (i.table.as_str(), i.row, i.start_sec, i.stop_sec)).collect();
        // The second trial ends where it starts: left out
        assert_eq!(rows, vec![("epochs", 0, 0.0, 10.0), ("trials", 0, 1.0, 2.0)]);
        assert!(read_intervals(&dir.join("missing")).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
