//! A backup is scoped to the proposed change. No screen values or proposed
//! inputs are a source of original values.
use super::*;
use sha2::{Digest, Sha256};
use std::time::SystemTime;

pub enum Choice {
    Save,
    Skip,
    Cancel,
}

#[derive(Clone, Copy)]
pub enum Failure {
    Cancelled,
    Save,
    Incomplete,
}

/// Called synchronously while the session owns the adapter. A retry repeats
/// only the verification, reads and file save, never any modifying request.
pub trait Prompt: Send + Sync {
    fn choose(&self) -> Choice;
    fn save(&self, backup: &Backup) -> Result<(), Failure>;
    fn retry(&self, failure: Failure) -> bool;
}

#[derive(Clone)]
pub struct Backup {
    pub unit: String,
    pub target: Found,
    pub second_line: Option<bool>,
    pub vehicle_fingerprint: String,
    pub time: SystemTime,
    pub settings: Vec<Original>,
}

#[derive(Clone, Serialize)]
pub struct Original {
    pub record: Option<Record>,
    /// Keep the entire original payload, including unnamed and reserved bits.
    pub bytes: Option<String>,
    pub values: BTreeMap<String, Option<String>>,
}

// The two numbering spaces must stay distinct even for the same numeric
// value. Keep this machine key separate from the human-readable settings.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Record {
    Standard(u16),
    Local(u8),
}

impl Record {
    fn read(self) -> Vec<u8> {
        match self {
            Self::Standard(id) => {
                let [hi, lo] = id.to_be_bytes();
                vec![0x22, hi, lo]
            }
            Self::Local(id) => vec![0x21, id],
        }
    }
}

pub(super) enum Source<'a> {
    Editor,
    Utility(Option<&'a EcuFile>),
}

pub(super) fn configuration(bytes: &[u8]) -> bool {
    matches!(bytes.first(), Some(0x2e | 0x3b))
}

impl<A: Adapter> Session<A> {
    pub(super) fn prepare_editor<'a>(
        &mut self,
        requests: impl IntoIterator<Item = &'a [u8]>,
    ) -> Result<(), Error> {
        if self.backup.is_none() || !self.expert {
            return Ok(());
        }
        let mut writes = Vec::new();
        for request in requests {
            self.check_request(request)?;
            if configuration(request) {
                writes.push(request);
            }
        }
        if writes.is_empty() {
            return Ok(());
        }
        self.reconnect()?;
        let found = self
            .open_ecu()?
            .found
            .clone()
            .ok_or(elm::Error::UnverifiedTarget)?;
        self.offer_backup(&found, &writes, Source::Editor)?;
        Ok(())
    }

    /// The caller still verifies every change immediately before sending.
    pub(super) fn offer_backup(
        &mut self,
        found: &Found,
        writes: &[&[u8]],
        source: Source<'_>,
    ) -> Result<(), elm::Error> {
        let Some(prompt) = self.backup.clone() else {
            return Ok(());
        };
        self.verify_change(found, writes[0])?;
        match prompt.choose() {
            Choice::Skip => return Ok(()),
            Choice::Cancel => return Err(elm::Error::BackupStopped),
            Choice::Save => {}
        }
        loop {
            let vin = self.verify_change(found, writes[0])?;
            let file = match source {
                Source::Editor => self.ecu.as_ref().map(|ecu| &ecu.file),
                Source::Utility(file) => file,
            };
            let backup = Backup {
                time: SystemTime::now(),
                unit: file.map(|file| file.name.clone()).unwrap_or_default(),
                target: found.clone(),
                second_line: self.can_line(),
                vehicle_fingerprint: hex::lower(&Sha256::digest(vin.as_bytes())),
                settings: writes
                    .iter()
                    .map(|write| original(&mut self.adapter, file, write))
                    .collect::<Result<_, _>>()?,
            };
            let incomplete = backup
                .settings
                .iter()
                .any(|s| s.bytes.is_none() || s.values.values().any(Option::is_none));
            let failure = match prompt.save(&backup) {
                Err(failure) => failure,
                Ok(()) if incomplete => Failure::Incomplete,
                Ok(()) => return Ok(()),
            };
            if !prompt.retry(failure) {
                return Err(elm::Error::BackupStopped);
            }
        }
    }
}

// Only read the same identifier, using the standard counterpart of each
// write service. A definition supplies names and decoding, never extra sends.
fn original(
    adapter: &mut impl Adapter,
    file: Option<&EcuFile>,
    write: &[u8],
) -> Result<Original, elm::Error> {
    let mut original = Original {
        record: match write {
            [0x2e, hi, lo, ..] => Some(Record::Standard(u16::from_be_bytes([*hi, *lo]))),
            [0x3b, id, ..] => Some(Record::Local(*id)),
            _ => None,
        },
        bytes: None,
        values: BTreeMap::new(),
    };
    let Some(record) = original.record else {
        return Ok(original);
    };
    let read = record.read();
    let header = read.len();
    if write.len() <= header {
        return Ok(original);
    }
    let reply = match adapter.request(&read) {
        Ok(bytes)
            if bytes.len() >= write.len()
                && bytes[0] == read[0] + 0x40
                && bytes[1..header] == read[1..] =>
        {
            original.bytes = Some(hex::upper(&bytes[header..]));
            Some(bytes)
        }
        Err(e) if e.requires_reconnect() => return Err(e),
        _ => None,
    };
    let Some(file) = file else {
        return Ok(original);
    };
    for request in &file.requests {
        let Some(bytes) = hex::parse(&request.sent_bytes) else {
            continue;
        };
        if bytes.len() == write.len() && bytes.starts_with(&write[..header]) {
            for name in request.inputs.keys() {
                original.values.entry(name.clone()).or_default();
            }
        }
        if bytes == read {
            for (name, item) in &request.outputs {
                if item.first_byte <= header {
                    continue;
                }
                let value = reply
                    .as_ref()
                    .filter(|r| r.len() >= request.min_bytes)
                    .and_then(|r| file.data.get(name)?.display(r, item, file.endian));
                original.values.insert(name.clone(), value);
            }
        }
    }
    Ok(original)
}
