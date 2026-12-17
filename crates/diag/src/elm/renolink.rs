//! The OBDLink SX copy sold for Renolink, a special case of an STN adapter
//! (`stn::Kind::Renolink`). It says "OBDLink SX r4.3.1" and "STN2120 v2.0.1", but
//! takes neither the STPX of a newer chip nor the framed requests of a plain
//! ELM327. ddt4all doesn't know it. All it needs apart from other adapters:
//!
//! - AT SP forgets the header, so `connect_can` sets the protocol first.
//! - Requests and replies are framed its own way (`renolink_exchange`).
//! - Commands wait for `SETTLE`, and replies for `REPLY_TIMEOUT`.

use std::time::Duration;

use super::stn::Kind;
use super::{Error, Reply};
use crate::hex;
use crate::proto::isotp;
use crate::transport::Transport;

/// Pause between the cable's prompt and the next command. At 1 Mbaud it garbled 1 in
/// 10 without, and still garbles about 1 in 250.
pub(super) const SETTLE: Duration = Duration::from_millis(20);

/// The 1 s of AT ST FF on an ELM327. AT ST doesn't make the cable wait past 0.5 s,
/// and an ABS takes 0.7 s to change session.
pub(super) const REPLY_TIMEOUT: &str = "STPTO 1020";

impl<T: Transport> super::Elm<T> {
    pub(super) fn is_renolink(&self) -> bool {
        self.stn_kind() == Some(Kind::Renolink)
    }

    /// Sends a request and cuts its reply into frames. Even with CAF0 the cable adds
    /// the length byte to what it sends, so the request goes without one, and must
    /// fit a frame. With one, the ECU would read it as the service: 04 clears faults.
    pub(super) fn renolink_exchange(&mut self, payload: &[u8]) -> Result<Reply, Error> {
        let [frame] = &isotp::frames(payload).map_err(Error::Frames)?[..] else {
            return Err(Error::Invalid(
                "The adapter can't send requests over 7 bytes".into(),
            ));
        };
        let mut reply = self.exchange(&hex::upper(&frame[1..]))?;
        let mut frames = Vec::new();
        for run in reply.frames {
            frames.extend(split(&run)?)
        }
        reply.frames = frames;
        Ok(reply)
    }
}

/// Accept unpadded single frames and zero or AA padding up to the
/// classic CAN boundary. A zero PCI cannot start another message.
fn split(mut run: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
    let invalid = || Error::Frames(isotp::Error::BadReply("invalid Renolink frame run"));
    let mut frames = Vec::new();
    while let Some(&pci) = run.first() {
        let mut len = match pci {
            1..=7 => usize::from(pci) + 1,
            0x10..=0x1f if run.len() >= 8 && (pci > 0x10 || run[1] > 7) => 8,
            0x20..=0x2f if run.len() >= 2 => 8.min(run.len()),
            _ => return Err(invalid()),
        };
        if pci <= 7
            && let Some(&pad @ (0 | 0xaa)) = run.get(len)
        {
            if !run
                .get(len..8)
                .is_some_and(|bytes| bytes.iter().all(|&b| b == pad))
            {
                return Err(invalid());
            }
            len = 8;
        }
        let (frame, rest) = run.split_at_checked(len).ok_or_else(invalid)?;
        frames.push(frame.to_vec());
        run = rest;
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_padded_pending_and_rejects_invalid_runs() {
        let frames = split(&hex::parse("037F22780000000004620102AA").unwrap()).unwrap();
        assert_eq!(
            Reply {
                frames,
                notes: vec![]
            }
            .reassemble(&[0x22, 1, 2])
            .unwrap(),
            [0x62, 1, 2, 0xaa]
        );
        for run in [
            "00",
            "086201020304050607",
            "037F22",
            "037F227800",
            "10090102",
            "21",
        ] {
            assert!(split(&hex::parse(run).unwrap()).is_err())
        }
    }
    #[test]
    fn cuts_apart_frames_that_came_run_together() {
        let split_hex = |run: &str| -> Vec<String> {
            split(&hex::parse(run).unwrap())
                .unwrap()
                .iter()
                .map(|frame| hex::upper(frame))
                .collect()
        };
        // A multi-frame reply.
        assert_eq!(
            split_hex("101461800102030421050607080910112212"),
            ["1014618001020304", "2105060708091011", "2212"]
        );
        // "Response pending", then the reply.
        assert_eq!(split_hex("037F21780462F1A0A5"), ["037F2178", "0462F1A0A5"]);
    }
}
