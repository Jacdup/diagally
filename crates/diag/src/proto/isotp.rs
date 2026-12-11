//! ISO-TP (ISO 15765-2): diagnostic messages of up to 4095 bytes carried in CAN
//! frames. Port of the framing in ddt4all's `elm.py` (`send_can`, `send_can_cfc0`).

use std::fmt;
use std::time::Duration;

use super::NegativeResponse;

/// Largest payload a first frame's 12-bit length can describe.
pub const MAX_PAYLOAD: usize = 0xFFF;

const SINGLE: u8 = 0;
const FIRST: u8 = 1;
const CONSECUTIVE: u8 = 2;
const FLOW_CONTROL: u8 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Nothing to send.
    Empty,
    /// Longer than `MAX_PAYLOAD`.
    TooLong(usize),
    /// No reply frames arrived.
    NoReply,
    /// Reply frames are missing, out of order or malformed.
    BadReply(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("empty request"),
            Self::TooLong(len) => write!(f, "request of {len} bytes exceeds {MAX_PAYLOAD}"),
            Self::NoReply => f.write_str("no reply"),
            Self::BadReply(reason) => write!(f, "bad reply: {reason}"),
        }
    }
}

impl std::error::Error for Error {}

/// The frames that carry `payload`: a single frame, or a first frame then
/// consecutive frames. Unpadded, as ddt4all sends them.
pub fn frames(payload: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
    match payload.len() {
        0 => Err(Error::Empty),
        len @ 1..=7 => Ok(vec![[&[len as u8], payload].concat()]),
        len if len > MAX_PAYLOAD => Err(Error::TooLong(len)),
        len => {
            let (first, rest) = payload.split_at(6);
            let mut frames = vec![[&[0x10 | (len >> 8) as u8, len as u8], first].concat()];
            for (i, chunk) in rest.chunks(7).enumerate() {
                frames.push([&[0x20 | ((i + 1) % 16) as u8], chunk].concat());
            }
            Ok(frames)
        }
    }
}

/// Frames that came run together, cut apart by their first byte: a single frame
/// as long as its length says, any other 8 bytes, or what is left.
pub fn split(run: &[u8]) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    let mut rest = run;
    while let Some(&first) = rest.first() {
        let len = match first >> 4 {
            0 => 1 + usize::from(first & 0x0F),
            _ => 8,
        };
        let (frame, after) = rest.split_at(len.min(rest.len()));
        frames.push(frame.to_vec());
        rest = after;
    }
    frames
}

/// Reassembles the reply to a request for `service` from the frames received,
/// as ddt4all does. Flow control frames are ignored, and so are "response
/// pending" notices when something else arrived too. If several single frames
/// arrived (an ECU broadcasting on its reply ID), the first that answers or
/// rejects `service` wins, else a multi-frame reply, else the first frame.
pub fn reassemble(frames: &[Vec<u8>], service: u8) -> Result<Vec<u8>, Error> {
    let frames: Vec<&[u8]> = frames
        .iter()
        .map(Vec::as_slice)
        .filter(|frame| !frame.is_empty() && kind(frame) != FLOW_CONTROL)
        .collect();
    let is_pending = |frame: &&[u8]| {
        single_payload(frame)
            .and_then(NegativeResponse::parse)
            .is_some_and(|negative| negative.is_pending())
    };
    let frames: Vec<&[u8]> = if frames.iter().all(is_pending) {
        frames
    } else {
        frames
            .into_iter()
            .filter(|frame| !is_pending(frame))
            .collect()
    };
    let Some(&first) = frames.first() else {
        return Err(Error::NoReply);
    };
    match kind(first) {
        SINGLE if frames.len() == 1 => single(first),
        SINGLE => {
            let positive = service.checked_add(0x40);
            let answers = |frame: &[u8]| {
                single_payload(frame)
                    .and_then(|payload| payload.first())
                    .is_some_and(|&sid| Some(sid) == positive || sid == NegativeResponse::SID)
            };
            if let Some(frame) = frames.iter().find(|frame| answers(frame)) {
                return single(frame);
            }
            match frames.iter().position(|frame| kind(frame) == FIRST) {
                Some(start) => multi(&frames[start..]),
                None => single(first),
            }
        }
        FIRST => multi(&frames),
        _ => Err(Error::BadReply("reply starts with a consecutive frame")),
    }
}

/// How the receiver wants the rest of a multi-frame message sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlowControl {
    pub status: FlowStatus,
    /// Consecutive frames to send before waiting for the next flow control;
    /// 0 means all of them.
    pub block_size: u8,
    /// Minimum gap between consecutive frames.
    pub separation_time: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowStatus {
    ContinueToSend,
    Wait,
    Overflow,
}

impl FlowControl {
    /// Reads a flow control frame. A missing block size or separation time
    /// defaults as in ddt4all (3 frames; the longest gap).
    pub fn parse(frame: &[u8]) -> Option<Self> {
        let (&pci, rest) = frame.split_first()?;
        if pci >> 4 != FLOW_CONTROL {
            return None;
        }
        let status = match pci & 0x0F {
            0 => FlowStatus::ContinueToSend,
            1 => FlowStatus::Wait,
            2 => FlowStatus::Overflow,
            _ => return None,
        };
        Some(Self {
            status,
            block_size: rest.first().copied().unwrap_or(3),
            separation_time: separation_time(rest.get(1).copied()),
        })
    }
}

/// STmin per ISO 15765-2: 0-127 ms, or 100-900 µs for F1-F9; reserved values mean
/// 127 ms. (ddt4all reads F1-F9 as 100-900 ms, only slower.)
fn separation_time(st_min: Option<u8>) -> Duration {
    match st_min {
        Some(ms @ 0..=0x7F) => Duration::from_millis(ms.into()),
        Some(tenths @ 0xF1..=0xF9) => Duration::from_micros(u64::from(tenths - 0xF0) * 100),
        _ => Duration::from_millis(127),
    }
}

fn kind(frame: &[u8]) -> u8 {
    frame[0] >> 4
}

fn single_payload(frame: &[u8]) -> Option<&[u8]> {
    if kind(frame) != SINGLE {
        return None;
    }
    match usize::from(frame[0] & 0x0F) {
        0 => None,
        len => frame.get(1..=len),
    }
}

fn single(frame: &[u8]) -> Result<Vec<u8>, Error> {
    single_payload(frame)
        .map(<[u8]>::to_vec)
        .ok_or(Error::BadReply("single frame is shorter than its length"))
}

/// A first frame and the consecutive frames after it.
fn multi(frames: &[&[u8]]) -> Result<Vec<u8>, Error> {
    let (first, rest) = frames.split_first().expect("called with a first frame");
    let len = match first {
        [pci, low, ..] => usize::from(pci & 0x0F) << 8 | usize::from(*low),
        _ => return Err(Error::BadReply("first frame without length")),
    };
    if len < 8 {
        return Err(Error::BadReply("first frame for a single-frame length"));
    }
    let mut payload = first.get(2..8).unwrap_or(&first[2..]).to_vec();
    for (i, frame) in rest.iter().enumerate() {
        if kind(frame) != CONSECUTIVE || usize::from(frame[0] & 0x0F) != (i + 1) % 16 {
            return Err(Error::BadReply("consecutive frame missing or out of order"));
        }
        payload.extend_from_slice(frame.get(1..8).unwrap_or(&frame[1..]));
    }
    if payload.len() < len {
        return Err(Error::BadReply("reply ends before its length"));
    }
    payload.truncate(len);
    Ok(payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex;

    fn frames_hex(payload: &str) -> Vec<String> {
        frames(&hex::parse(payload).unwrap())
            .unwrap()
            .iter()
            .map(|frame| hex::upper(frame))
            .collect()
    }

    fn reply(frames: &[&str], service: u8) -> Result<String, Error> {
        let frames: Vec<Vec<u8>> = frames.iter().map(|f| hex::parse(f).unwrap()).collect();
        reassemble(&frames, service).map(|payload| hex::upper(&payload))
    }

    #[test]
    fn short_payload_is_one_frame() {
        assert_eq!(frames_hex("3E"), ["013E"]);
        assert_eq!(frames_hex("2EF19011223344"), ["072EF19011223344"]);
    }

    #[test]
    fn cuts_apart_frames_that_came_run_together() {
        let split_hex = |run: &str| -> Vec<String> {
            split(&hex::parse(run).unwrap())
                .iter()
                .map(|frame| hex::upper(frame))
                .collect()
        };
        // As an OBDLink SX (STN2120) shows a multi-frame reply.
        assert_eq!(
            split_hex("101461800102030421050607080910112212"),
            ["1014618001020304", "2105060708091011", "2212"]
        );
        // "Response pending", then the reply.
        assert_eq!(split_hex("037F21780462F1A0A5"), ["037F2178", "0462F1A0A5"]);
    }

    #[test]
    fn long_payload_is_first_and_consecutive_frames() {
        assert_eq!(
            frames_hex("2EF19041424344454647"),
            ["100A2EF190414243", "2144454647"]
        );
        let payload = "AB".repeat(6 + 7 * 16 + 1);
        let frames = frames_hex(&payload);
        assert_eq!(frames.len(), 18);
        assert_eq!(&frames[0][..4], "1077");
        assert_eq!(&frames[15][..2], "2F");
        assert_eq!(&frames[16][..2], "20", "sequence numbers wrap after F");
        assert_eq!(frames[17], "21AB");
    }

    #[test]
    fn rejects_empty_and_oversized_payloads() {
        assert_eq!(frames(&[]), Err(Error::Empty));
        assert_eq!(
            frames(&[0; MAX_PAYLOAD + 1]),
            Err(Error::TooLong(MAX_PAYLOAD + 1))
        );
        assert!(frames(&[0; MAX_PAYLOAD]).is_ok());
    }

    #[test]
    fn reassembles_single_frame_ignoring_padding() {
        assert_eq!(reply(&["0562F1904142AA"], 0x22).unwrap(), "62F1904142");
        assert_eq!(reply(&["03622201AAAAAAAA"], 0x22).unwrap(), "622201");
    }

    #[test]
    fn reassembles_multi_frame_reply() {
        let frames = ["101462F190564631", "2152313233343536", "2237383930414243"];
        assert_eq!(
            reply(&frames, 0x22).unwrap(),
            "62F1905646315231323334353637383930414243"
        );
    }

    #[test]
    fn ignores_flow_control_and_pending_notices() {
        assert_eq!(
            reply(&["300000", "037F2278", "0450C0AABB"], 0x10).unwrap(),
            "50C0AABB"
        );
        assert_eq!(
            reply(&["037F3178", "037F3178", "0471010203"], 0x31).unwrap(),
            "71010203"
        );
        // Only notices: the caller sees "pending" and keeps waiting.
        assert_eq!(reply(&["037F3178"], 0x31).unwrap(), "7F3178");
    }

    #[test]
    fn picks_the_answer_among_broadcasts() {
        let broadcasts = ["0401020304", "0405060708"];
        assert_eq!(
            reply(&[broadcasts[0], "0261A2", broadcasts[1]], 0x21).unwrap(),
            "61A2"
        );
        assert_eq!(reply(&[broadcasts[0], "037F2112"], 0x21).unwrap(), "7F2112");
        let multi = [broadcasts[0], "100961A201020304", "2105060708"];
        assert_eq!(reply(&multi, 0x21).unwrap(), "61A201020304050607");
        // Nothing answers: ddt4all falls back to the first frame.
        assert_eq!(reply(&broadcasts, 0x21).unwrap(), "01020304");
    }

    #[test]
    fn rejects_broken_replies() {
        assert_eq!(reply(&[], 0x22), Err(Error::NoReply));
        assert_eq!(reply(&["300000"], 0x22), Err(Error::NoReply));
        let bad = |frames: &[&str]| matches!(reply(frames, 0x22), Err(Error::BadReply(_)));
        assert!(bad(&["101462F190564631"]), "first frame only");
        assert!(
            bad(&["101462F190564631", "2252313233343536"]),
            "sequence gap"
        );
        assert!(
            bad(&["101462F190564631", "2152313233343536"]),
            "frames missing"
        );
        assert!(bad(&["2152313233343536"]), "starts mid-message");
        assert!(bad(&["0662F190"]), "single frame cut short");
        assert!(bad(&["00"]), "single frame of length 0");
        assert!(bad(&["100562F19041"]), "first frame for a short length");
    }

    #[test]
    fn parses_flow_control() {
        let fc = |frame: &str| FlowControl::parse(&hex::parse(frame).unwrap());
        assert_eq!(
            fc("300814"),
            Some(FlowControl {
                status: FlowStatus::ContinueToSend,
                block_size: 8,
                separation_time: Duration::from_millis(20)
            })
        );
        assert_eq!(fc("3100F5").unwrap().status, FlowStatus::Wait);
        assert_eq!(
            fc("3100F5").unwrap().separation_time,
            Duration::from_micros(500)
        );
        assert_eq!(
            fc("320080").unwrap().separation_time,
            Duration::from_millis(127)
        );
        let defaults = fc("30").unwrap();
        assert_eq!(
            (defaults.block_size, defaults.separation_time),
            (3, Duration::from_millis(127))
        );
        assert_eq!(fc("33"), None);
        assert_eq!(fc("0262F1"), None);
    }
}
