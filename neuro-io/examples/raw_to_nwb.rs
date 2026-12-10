//! A raw `.bin` with its JSON sidecar, written as an NWB Zarr store (the recording kept as int16
//! with its gain): `cargo run --release --example raw_to_nwb --features raw,nwb -- rec.bin
//! rec.nwb.zarr [metadata.yaml]`. Without a metadata file, the session start is the file's time.

use std::path::PathBuf;

use neuro_io::nwb::metadata_file::MetadataFile;
use neuro_io::nwb::{NwbOptions, plan, write};
use neuro_io::raw::Raw;
use neuro_io::reader::Reader;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [bin, out, rest @ ..] = args.as_slice() else {
        return Err("usage: raw_to_nwb <rec.bin> <out.nwb.zarr> [metadata.yaml]".into());
    };
    let mut session = Raw.open(bin, &Default::default())?;
    let mut meta = match rest.first() {
        Some(m) => MetadataFile::load(m)?,
        None => MetadataFile::template(&session),
    };
    if meta.session.start_time.is_none() {
        let modified: chrono_like::Stamp = std::fs::metadata(bin)?.modified()?.into();
        meta.session.start_time = Some(modified.0);
    }
    if meta.session.description.is_none() {
        meta.session.description = Some(format!("{} (raw int16, converted by neuro-io)", bin.display()));
    }
    let nwb = plan(&mut session, &meta, || format!("{:x}", std::process::id()));
    for issue in &nwb.issues {
        eprintln!("{:?}: {}", issue.level, issue.message);
    }
    let summary = write(&session, &nwb, out, &NwbOptions::default(), &|p| {
        eprint!("\r{:>5.1} %", 100.0 * p.done as f64 / p.total.max(1) as f64)
    })?;
    eprintln!();
    println!("{} series, {} samples in {:.1} s → {}", summary.series, summary.samples, summary.seconds, summary.path);
    Ok(())
}

/// RFC 3339 (UTC) from a file time, without a date crate.
mod chrono_like {
    pub struct Stamp(pub String);
    impl From<std::time::SystemTime> for Stamp {
        fn from(t: std::time::SystemTime) -> Self {
            let s = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
            let (days, rem) = (s.div_euclid(86_400), s.rem_euclid(86_400));
            // Civil date from days since 1970 (Howard Hinnant's algorithm)
            let z = days + 719_468;
            let era = z.div_euclid(146_097);
            let doe = z - era * 146_097;
            let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            let y = yoe + era * 400 + i64::from(m <= 2);
            Stamp(format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60))
        }
    }
}
