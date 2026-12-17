//! ISO-TP transmission and correlation of complete messages with a request.
use super::*;
use isotp::FlowControl;

impl<T: Transport> Elm<T> {
    /// Sends a request's frames at the pace of the ECU's flow control. If
    /// `counted`, the adapter waits for one frame of the reply only.
    pub(super) fn send_paced(&mut self, payload: &[u8], counted: bool) -> Result<Reply, Error> {
        let frames: Vec<String> = isotp::frames(payload)
            .map_err(Error::Frames)?
            .iter()
            .map(|frame| hex::upper(frame))
            .collect();
        let mut remaining = 0;
        let mut gap = Duration::ZERO;
        let mut muted = false;
        for (index, frame) in frames.iter().enumerate() {
            let last = index + 1 == frames.len();
            let boundary = index == 0 || remaining == 1;
            let mute = !last && !boundary;
            if muted != mute {
                self.configure(if mute { "AT R0" } else { "AT R1" })?;
                muted = mute;
            }
            if index > 0 {
                thread::sleep(gap);
            }
            if muted {
                let response = self.raw(frame)?;
                if !response.trim_end().ends_with('>')
                    || reply_lines(&response, frame).next().is_some()
                {
                    self.invalidate();
                    return Err(Error::Configuration("muted transmission".into()));
                }
                remaining -= 1;
                continue;
            }
            let command = if counted && last && frame.len() < 16 {
                format!("{frame}1")
            } else {
                frame.clone()
            };
            let reply = self.exchange(&command)?;
            if last {
                return Ok(reply);
            }
            let flow = reply.clear_to_send()?;
            remaining = if flow.block_size == 0 {
                usize::MAX
            } else {
                flow.block_size.into()
            };
            gap = flow.separation_time;
        }
        unreachable!("frames rejects empty requests")
    }
}

/// An adapter's reply: hex lines (CAN frames or K-line messages) and other notes.
#[derive(Default)]
pub(super) struct Reply {
    pub(super) frames: Vec<Vec<u8>>,
    pub(super) notes: Vec<String>,
}

impl Reply {
    pub(super) fn parse(text: &str, command: &str) -> Self {
        let mut reply = Self::default();
        for line in reply_lines(text, command) {
            match hex::parse(line).filter(|bytes| !bytes.is_empty()) {
                Some(bytes) => reply.frames.push(bytes),
                None => reply.notes.push(line.to_owned()),
            }
        }
        reply
    }

    // WAIT and a later CTS can arrive in the same prompt window. Once
    // the prompt returns there is no passive receive on a plain ELM.
    fn clear_to_send(&self) -> Result<FlowControl, Error> {
        use isotp::FlowStatus;
        let failed = || Error::Adapter("missing or invalid flow control".into());
        if !self.notes.is_empty() {
            return Err(failed());
        }
        for (index, frame) in self.frames.iter().take(4).enumerate() {
            if !(3..=8).contains(&frame.len()) {
                return Err(failed());
            }
            let flow = FlowControl::parse(frame).ok_or_else(failed)?;
            match flow.status {
                FlowStatus::ContinueToSend if index + 1 == self.frames.len() => return Ok(flow),
                FlowStatus::ContinueToSend => return Err(failed()),
                FlowStatus::Wait => continue,
                FlowStatus::Overflow => return Err(failed()),
            }
        }
        Err(failed())
    }
    pub(super) fn reassemble(self, request: &[u8]) -> Result<Vec<u8>, Error> {
        let mut messages = Vec::new();
        let mut malformed = None;
        let mut frames = self.frames.as_slice();
        while let Some((first, rest)) = frames.split_first() {
            let n = if first[0] >> 4 == 1 {
                1 + rest.iter().take_while(|f| f[0] >> 4 == 2).count()
            } else {
                1
            };
            match isotp::reassemble(&frames[..n], request[0]) {
                Ok(message) => messages.push(message),
                Err(isotp::Error::NoReply) => {}
                Err(e) => malformed = Some(e),
            }
            frames = &frames[n..];
        }
        if messages.is_empty() {
            return Err(malformed.map(Error::Frames).unwrap_or_else(|| self.error()));
        }
        select_reply(request, messages)
    }

    pub(super) fn error(self) -> Error {
        if self.notes.is_empty() {
            Error::Frames(isotp::Error::NoReply)
        } else {
            Error::Adapter(self.notes.join("; "))
        }
    }
}

/// Prefer a complete matching answer over a pending notice or unrelated traffic.
pub(super) fn select_reply(request: &[u8], messages: Vec<Vec<u8>>) -> Result<Vec<u8>, Error> {
    let mut pending = None;
    for message in messages {
        if answers(request, &message) {
            return Ok(message);
        }
        if is_pending(&message) && message[1] == request[0] {
            pending = Some(message)
        }
    }
    pending.ok_or(Error::Mismatch)
}

pub(crate) fn validate(request: &[u8], reply: Vec<u8>) -> Result<Vec<u8>, Error> {
    if !request.is_empty() && answers(request, &reply) {
        Ok(reply)
    } else {
        Err(Error::Mismatch)
    }
}

pub(super) fn answers(request: &[u8], reply: &[u8]) -> bool {
    if let Some(negative) = NegativeResponse::parse(reply) {
        return negative.service == request[0] && !negative.is_pending();
    }
    let identifier = match request[0] {
        0x22 | 0x2E => 1..3,
        0x1A | 0x21 => 1..2,
        _ => 1..1,
    };
    reply.first() == request[0].checked_add(0x40).as_ref()
        && request.get(identifier.clone()).is_some()
        && reply.get(identifier.clone()) == request.get(identifier)
}
