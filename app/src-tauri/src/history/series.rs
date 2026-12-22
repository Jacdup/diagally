//! Keep long drives out of the summary JSON. Each day's committed byte count
//! is published atomically with its totals. A retry replaces an unfinished tail.
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Store, load};
use crate::{Result, text};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Sample(pub u64, pub bool, pub BTreeMap<u16, f64>);

/// Epoch milliseconds, value, and whether to start a new line.
pub(super) type Point = (u64, f64, bool);

pub(super) fn path(history: &Path, key: &str) -> PathBuf {
    // No path characters from a history key can reach the filesystem.
    let name = diag::hex::lower(key.as_bytes());
    history.with_extension("samples").join(name + ".jsonl")
}

pub(super) fn append(history: &Path, key: &str, bytes: u64, samples: &[Sample]) -> Result<u64> {
    if samples.is_empty() {
        return Ok(bytes);
    }
    let file = path(history, key);
    fs::create_dir_all(file.parent().unwrap()).map_err(text)?;
    let mut out = fs::OpenOptions::new()
        .create(bytes == 0)
        .write(true)
        .truncate(false)
        .open(file)
        .map_err(text)?;
    if out.metadata().map_err(text)?.len() < bytes {
        return Err("Incomplete recording".into());
    }
    out.set_len(bytes).map_err(text)?;
    out.seek(SeekFrom::Start(bytes)).map_err(text)?;
    let mut writer = BufWriter::new(out);
    for sample in samples {
        serde_json::to_writer(&mut writer, sample).map_err(text)?;
        writer.write_all(b"\n").map_err(text)?;
    }
    writer.flush().map_err(text)?;
    writer.get_ref().sync_data().map_err(text)?;
    writer.stream_position().map_err(text)
}

impl Store {
    pub(super) fn points(&self, history: &Path, key: &str, id: u16) -> Result<Vec<Point>> {
        let mut points = Vec::new();
        let mut gap = true;
        let mut collect = |sample: &Sample| {
            if let Some(&value) = sample.2.get(&id) {
                points.push((sample.0, value, gap || sample.1));
                gap = false;
            } else {
                gap = true;
            }
        };
        if key.ends_with("|demo") {
            if let Some(day) = self.buffer.lock().map_err(text)?.demo.get(key) {
                day.samples.iter().for_each(collect);
            }
        } else {
            if let Some(error) = self.flush_pending(history)?.remove(key) {
                return Err(error);
            }
            let bytes = load(history)?.get(key).map_or(0, |day| day.sample_bytes);
            if bytes > 0 {
                let file = fs::File::open(path(history, key)).map_err(text)?;
                if file.metadata().map_err(text)?.len() < bytes {
                    return Err("Incomplete recording".into());
                }
                for line in BufReader::new(file.take(bytes)).lines() {
                    collect(&serde_json::from_str(&line.map_err(text)?).map_err(text)?);
                }
            }
        }
        Ok(points)
    }
}
