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
                self.configure(if mute {
                    command::RESPONSES_OFF
                } else {
                    command::RESPONSES_ON
                })?;
                muted = mute;
            }
            if index > 0 {
                thread::sleep(gap);
            }
            let paced;
            let frame = if self.host_frames {
                let wait = if !last && boundary { ",R:1" } else { "" };
                paced = format!("STPX D:{frame}{wait}");
                &paced
            } else {
                frame
            };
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

pub fn validate(request: &[u8], reply: Vec<u8>) -> Result<Vec<u8>, Error> {
    if !request.is_empty() && answers(request, &reply) {
        Ok(reply)
    } else {
        Err(Error::Mismatch)
    }
}

pub(crate) fn answers(request: &[u8], reply: &[u8]) -> bool {
    let Some((&service, args)) = request.split_first() else {
        return false;
    };
    if let Some(negative) = NegativeResponse::parse(reply) {
        return negative.service == service && !negative.is_pending();
    }
    if reply.is_empty() || service.checked_add(0x40) != reply.first().copied() {
        return false;
    }
    // KWP after-sales sessions and legacy tester-present may omit the echo.
    if request == [0x10, 0xc0] && reply == [0x50] {
        return true;
    }
    let data = &reply[1..];
    // OBD-on-UDS batches may return a requested subset in another order.
    // obd::parse checks the complete set, lengths and duplicates.
    if service == 0x22 && args.len() > 2 && args.chunks(2).all(|did| matches!(did, [0xf4, _])) {
        return args.chunks(2).any(|did| data.starts_with(did));
    }
    let (count, subfunction) = match service {
        0x3e if args.is_empty() => return true,
        0x10 | 0x11 | 0x19 | 0x27 | 0x28 | 0x3e | 0x85 => (1, true),
        0x31 if args.len() >= 3 => (3, true),
        0x31 | 0x32 | 0x33 | 0x1a | 0x21 | 0x30 | 0x3b | 0x36 => (1, false),
        0x22 | 0x24 | 0x2e | 0x2f => (2, false),
        _ => return true,
    };
    if args.len() < count || data.len() < count {
        return false;
    }
    let mask = if subfunction && !(service == 0x10 && matches!(args[0], 0x81 | 0x85 | 0xc0)) {
        0x7f
    } else {
        0xff
    };
    args[0] & mask == data[0] && args[1..count] == data[1..count]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_conflicting_echoes() {
        for (request, correct, wrong) in [
            ("1003", "5003", "5001"),
            ("1902FF", "5902FF", "5901FF"),
            ("31011234", "71011234", "71011235"),
            ("31011234", "71011234", "71021234"),
            ("1101", "5101", "5102"),
            ("2E010200", "6E0102", "6E0103"),
            ("2701", "6701", "6702"),
            ("3E80", "7E00", "7E01"),
        ] {
            let bytes = |s| hex::parse(s).unwrap();
            assert!(answers(&bytes(request), &bytes(correct)));
            assert!(!answers(&bytes(request), &bytes(wrong)));
        }
        assert!(!answers(&[0x10, 3], &[0x50]));
    }
}

#[test]
fn accepts_only_requested_f4_batch_identifiers() {
    let batch = &[0x22, 0xf4, 12, 0xf4, 13];
    assert!(answers(batch, &[0x62, 0xf4, 13, 1]));
    assert!(!answers(batch, &[0x62, 0xf4, 14, 1]));
}
