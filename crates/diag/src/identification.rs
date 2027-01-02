//! Vehicle information from ISO 15031-5 (SAE J1979) and ISO 14229-1.

use std::time::{Duration, Instant};

use serde::Serialize;

use crate::{db::Protocol, elm, hex, session::Adapter};

#[derive(Debug, Clone, Default, Serialize)]
pub struct VehicleInformation {
    pub obd: Vec<ObdInformation>,
    pub uds: Vec<UdsInformation>,
    pub gateway_vin: Option<String>,
}

/// Time to start optional identification reads. An exchange already on the
/// wire must finish normally to leave the adapter ready for its next request.
pub const READ_BUDGET: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Default, Serialize)]
pub struct ObdInformation {
    pub ecu: &'static str,
    pub vin: Option<String>,
    pub ecu_name: Option<String>,
    pub calibration_ids: Vec<String>,
    pub calibration_verification_numbers: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct UdsInformation {
    pub ecu: String,
    pub bus: Protocol,
    pub vin: Option<String>,
    pub software_version: Option<String>,
    pub supplier_software_number: Option<String>,
    pub supplier_software_version: Option<String>,
    pub supplier: Option<String>,
    pub hardware_number: Option<String>,
    pub uds_version: Option<String>,
}

impl VehicleInformation {
    /// Keep each source's VIN when optional fields arrive, without duplicating
    /// that source or losing the other responders in a partial snapshot.
    pub(crate) fn update_obd(&mut self, row: &ObdInformation) {
        match self.obd.iter_mut().find(|r| r.ecu == row.ecu) {
            Some(old) => old.clone_from(row),
            None => self.obd.push(row.clone()),
        }
    }

    pub(crate) fn update_uds(&mut self, row: &UdsInformation) {
        match self
            .uds
            .iter_mut()
            .find(|r| r.ecu == row.ecu && r.bus == row.bus)
        {
            Some(old) => old.clone_from(row),
            None => self.uds.push(row.clone()),
        }
    }
}

/// Positive replies must echo the requested InfoType or DID.
fn read(
    adapter: &mut impl Adapter,
    request: &[u8],
    echo: &[u8],
    deadline: Instant,
) -> Result<Option<Vec<u8>>, elm::Error> {
    if Instant::now() >= deadline {
        return Ok(None);
    }
    match adapter.request(request) {
        Ok(reply) => Ok(reply.strip_prefix(echo).map(<[u8]>::to_vec)),
        Err(error) if error.requires_reconnect() => Err(error),
        Err(_) => Ok(None),
    }
}

pub(crate) fn obd(
    adapter: &mut impl Adapter,
    mut row: ObdInformation,
    deadline: Instant,
    mut update: impl FnMut(&ObdInformation),
) -> Result<(), elm::Error> {
    let mut ask = |kind| read(adapter, &[0x09, kind], &[0x49, kind], deadline);
    let supported = ask(0x00)?
        .and_then(|data| <[u8; 4]>::try_from(data).ok())
        .map(u32::from_be_bytes);
    let mut info = |kind| {
        if supported.is_some_and(|bits| bits & (1u32 << (32 - kind)) != 0) {
            ask(kind)
        } else {
            Ok(None)
        }
    };
    row.ecu_name = info(0x0a)?.as_deref().and_then(|data| match data {
        [1, a, b, c, d, b'-', name @ ..] if name.len() == 15 => ascii(&[*a, *b, *c, *d])
            .zip(ascii(name))
            .map(|(acronym, name)| format!("{acronym} - {name}")),
        _ => None,
    });
    if row.ecu_name.is_some() {
        update(&row);
    }
    row.calibration_ids = records(info(0x04)?.as_deref(), 16)
        .filter_map(ascii)
        .collect();
    if !row.calibration_ids.is_empty() {
        update(&row);
    }
    row.calibration_verification_numbers =
        records(info(0x06)?.as_deref(), 4).map(hex::upper).collect();
    if !row.calibration_verification_numbers.is_empty() {
        update(&row);
    }
    Ok(())
}

pub(crate) fn uds(
    adapter: &mut impl Adapter,
    mut row: UdsInformation,
    deadline: Instant,
    mut update: impl FnMut(&UdsInformation),
) -> Result<(), elm::Error> {
    let mut ask = |did: u16| {
        let [hi, lo] = did.to_be_bytes();
        read(adapter, &[0x22, hi, lo], &[0x62, hi, lo], deadline)
    };
    row.uds_version = ask(0xff00)?.as_deref().and_then(uds_version);
    if row.uds_version.is_some() {
        update(&row);
    }
    let mut field = |did, select: fn(&mut UdsInformation) -> &mut Option<String>| {
        if let Some(value) = ask(did)?.as_deref().and_then(identifier) {
            *select(&mut row) = Some(value);
            update(&row);
        }
        Ok::<_, elm::Error>(())
    };
    field(0xf189, |r| &mut r.software_version)?;
    field(0xf194, |r| &mut r.supplier_software_number)?;
    field(0xf195, |r| &mut r.supplier_software_version)?;
    field(0xf18a, |r| &mut r.supplier)?;
    field(0xf191, |r| &mut r.hardware_number)?;
    Ok(())
}

pub(crate) fn obd_vin(
    adapter: &mut impl Adapter,
    deadline: Instant,
) -> Result<Option<String>, elm::Error> {
    Ok(read(adapter, &[0x09, 0x02], &[0x49, 0x02, 0x01], deadline)?
        .as_deref()
        .and_then(parse_vin))
}

pub(crate) fn uds_vin(
    adapter: &mut impl Adapter,
    deadline: Instant,
) -> Result<Option<String>, elm::Error> {
    Ok(
        read(adapter, &[0x22, 0xf1, 0x90], &[0x62, 0xf1, 0x90], deadline)?
            .as_deref()
            .and_then(parse_vin),
    )
}

fn records(data: Option<&[u8]>, width: usize) -> impl Iterator<Item = &[u8]> {
    match data {
        Some([count, bytes @ ..]) if bytes.len() == usize::from(*count) * width => bytes,
        _ => &[],
    }
    .chunks_exact(width)
}

pub(crate) fn parse_vin(bytes: &[u8]) -> Option<String> {
    if bytes.len() != 17
        || bytes.iter().all(|&byte| byte == b'0')
        || !bytes.iter().all(
            |byte| matches!(byte, b'0'..=b'9' | b'A'..=b'H' | b'J'..=b'N' | b'P' | b'R'..=b'Z'),
        )
    {
        return None;
    }
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

fn ascii(bytes: &[u8]) -> Option<String> {
    let bytes = bytes.trim_ascii();
    let end = bytes.iter().rposition(|byte| *byte != 0 && *byte != b' ')?;
    let bytes = &bytes[..=end];
    bytes
        .iter()
        .all(|byte| matches!(byte, 0x20..=0x7e))
        .then(|| String::from_utf8_lossy(bytes).trim().to_owned())
}

/// The meaning of the DID is standard but some ECUs encode its value in binary.
fn identifier(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() || bytes.iter().all(|byte| matches!(byte, 0 | 0xff | b' ')) {
        return None;
    }
    ascii(bytes).or_else(|| Some(format!("0x{}", hex::upper(bytes))))
}

fn uds_version(bytes: &[u8]) -> Option<String> {
    match bytes {
        [major, minor, revision, 0] if *major != 0 => Some(format!("{major}.{minor}.{revision}.0")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_only_complete_vins() {
        assert_eq!(
            parse_vin(b"ZZZTEST0000000001").as_deref(),
            Some("ZZZTEST0000000001")
        );
        assert_eq!(parse_vin(b"ZZZTEST000000000"), None);
        assert_eq!(parse_vin(b"ZZZTEST000000000Q"), None);
        assert_eq!(parse_vin(b"00000000000000000"), None);
    }

    #[test]
    fn checks_obd_record_counts_and_uses_standard_uds_version_format() {
        assert_eq!(records(Some(&[2, 0xAA, 0xBB, 0xCC, 0xDD]), 4).count(), 0);
        assert_eq!(uds_version(&[3, 1, 4, 0]).as_deref(), Some("3.1.4.0"));
        assert_eq!(uds_version(&[3, 1, 4, 5]), None);
        assert_eq!(identifier(&[0x12, 0x34]).as_deref(), Some("0x1234"));
    }
}
