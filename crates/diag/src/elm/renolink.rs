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
        reply.frames = reply.frames.iter().flat_map(|run| split(run)).collect();
        Ok(reply)
    }
}

/// Frames that came run together, cut apart by their first byte: a single frame
/// as long as its length says, any other 8 bytes, or what is left.
fn split(run: &[u8]) -> Vec<Vec<u8>> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuts_apart_frames_that_came_run_together() {
        let split_hex = |run: &str| -> Vec<String> {
            split(&hex::parse(run).unwrap())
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
