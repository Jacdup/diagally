//! Vehicle information from ISO 15031-5 (SAE J1979) and ISO 14229-1.

use std::time::{Duration, Instant};

use serde::Serialize;

use crate::{db::Protocol, elm, hex, session::Adapter};

#[derive(Debug, Default, Serialize)]
pub struct VehicleInformation {
    pub obd: Vec<ObdInformation>,
    pub uds: Vec<UdsInformation>,
    pub gateway_vin: Option<String>,
}

/// Time to start optional identification reads. An exchange already on the
/// wire must finish normally to leave the adapter ready for its next request.
pub const READ_BUDGET: Duration = Duration::from_secs(3);

#[derive(Debug, Serialize)]
pub struct ObdInformation {
    pub ecu: &'static str,
    pub vin: Option<String>,
    pub ecu_name: Option<String>,
    pub calibration_ids: Vec<String>,
    pub calibration_verification_numbers: Vec<String>,
}

#[derive(Debug, Serialize)]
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
    ecu: &'static str,
    vin: Option<String>,
    deadline: Instant,
) -> Result<Option<ObdInformation>, elm::Error> {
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
    let ecu_name = info(0x0a)?.as_deref().and_then(|data| match data {
        [1, a, b, c, d, b'-', name @ ..] if name.len() == 15 => ascii(&[*a, *b, *c, *d])
            .zip(ascii(name))
            .map(|(acronym, name)| format!("{acronym} - {name}")),
        _ => None,
    });
    let calibration_ids = records(info(0x04)?.as_deref(), 16)
        .filter_map(ascii)
        .collect::<Vec<_>>();
    let calibration_verification_numbers = records(info(0x06)?.as_deref(), 4)
        .map(hex::upper)
        .collect::<Vec<_>>();
    Ok((vin.is_some()
        || ecu_name.is_some()
        || !calibration_ids.is_empty()
        || !calibration_verification_numbers.is_empty())
    .then_some(ObdInformation {
        ecu,
        vin,
        ecu_name,
        calibration_ids,
        calibration_verification_numbers,
    }))
}

pub(crate) fn uds(
    adapter: &mut impl Adapter,
    ecu: String,
    bus: Protocol,
    vin: Option<String>,
    deadline: Instant,
) -> Result<Option<UdsInformation>, elm::Error> {
    let mut ask = |did: u16| {
        let [hi, lo] = did.to_be_bytes();
        read(adapter, &[0x22, hi, lo], &[0x62, hi, lo], deadline)
    };
    let uds_version = ask(0xff00)?.as_deref().and_then(uds_version);
    let mut identifier = |did| Ok::<_, elm::Error>(ask(did)?.as_deref().and_then(identifier));
    let software_version = identifier(0xf189)?;
    let supplier_software_number = identifier(0xf194)?;
    let supplier_software_version = identifier(0xf195)?;
    let supplier = identifier(0xf18a)?;
    let hardware_number = identifier(0xf191)?;
    Ok((vin.is_some()
        || software_version.is_some()
        || supplier_software_number.is_some()
        || supplier_software_version.is_some()
        || supplier.is_some()
        || hardware_number.is_some()
        || uds_version.is_some())
    .then_some(UdsInformation {
        ecu,
        bus,
        vin,
        software_version,
        supplier_software_number,
        supplier_software_version,
        supplier,
        hardware_number,
        uds_version,
    }))
}

/// A VIN alone is shared by all controllers. Keep every calibration record
/// in wire order so a partial or changed set cannot match a previous read.
pub(crate) fn emissions_identity(
    adapter: &mut impl Adapter,
    deadline: Instant,
) -> Result<Option<(String, Vec<u8>)>, elm::Error> {
    let Some(vin) = obd_vin(adapter, deadline)? else {
        return Ok(None);
    };
    let Some(ids) = read(adapter, &[0x09, 0x04], &[0x49, 0x04], deadline)? else {
        return Ok(None);
    };
    let valid = {
        let mut fields = records(Some(&ids), 16);
        fields.next().and_then(ascii).is_some() && fields.all(|field| ascii(field).is_some())
    };
    if !valid {
        return Ok(None);
    }
    Ok(Some((vin, ids)))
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

fn parse_vin(bytes: &[u8]) -> Option<String> {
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
