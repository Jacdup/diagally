//! Byte link to a diagnostic adapter (serial, Bluetooth-serial or TCP).
//!
//! The ELM driver talks only to this trait, so tests can replay recorded
//! adapter sessions without hardware.

use std::io;
use std::time::Duration;

pub trait Transport {
    /// Sends all of `data` to the adapter.
    fn write(&mut self, data: &[u8]) -> io::Result<()>;

    /// Reads until `delim` arrives (included in the result) or `timeout` expires.
    ///
    /// A timeout is not an error: the bytes received so far are returned without
    /// `delim`, because slow adapters often still send useful partial output.
    /// Callers check `ends_with(&[delim])`. `Err` means the link itself failed.
    fn read_until(&mut self, delim: u8, timeout: Duration) -> io::Result<Vec<u8>>;
}

/// Test double that replays a recorded session: each write must match the next
/// recorded request exactly, and the following read returns its recorded reply.
#[cfg(test)]
pub(crate) struct ScriptedTransport {
    script: std::collections::VecDeque<(Vec<u8>, Vec<u8>)>,
    pending_reply: Option<Vec<u8>>,
}

#[cfg(test)]
impl ScriptedTransport {
    pub(crate) fn new<R: AsRef<[u8]>, A: AsRef<[u8]>>(exchanges: &[(R, A)]) -> Self {
        let script = exchanges
            .iter()
            .map(|(req, reply)| (req.as_ref().to_vec(), reply.as_ref().to_vec()))
            .collect();
        Self {
            script,
            pending_reply: None,
        }
    }

    /// Panics if any recorded exchange was never played.
    pub(crate) fn assert_finished(&self) {
        assert!(
            self.script.is_empty(),
            "{} recorded exchange(s) not played, next request: {:?}",
            self.script.len(),
            self.script
                .front()
                .map(|(req, _)| String::from_utf8_lossy(req))
        );
    }
}

#[cfg(test)]
impl Transport for ScriptedTransport {
    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        let (expected, reply) = self.script.pop_front().unwrap_or_else(|| {
            panic!(
                "unexpected write after script ended: {:?}",
                String::from_utf8_lossy(data)
            )
        });
        assert_eq!(
            String::from_utf8_lossy(data),
            String::from_utf8_lossy(&expected),
            "write does not match recorded request"
        );
        self.pending_reply = Some(reply);
        Ok(())
    }

    fn read_until(&mut self, delim: u8, _timeout: Duration) -> io::Result<Vec<u8>> {
        let mut reply = self.pending_reply.take().unwrap_or_default();
        // A recorded reply without `delim` replays as a timeout with partial data.
        if let Some(end) = reply.iter().position(|&b| b == delim) {
            let rest = reply.split_off(end + 1);
            if !rest.is_empty() {
                self.pending_reply = Some(rest);
            }
        }
        Ok(reply)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Duration = Duration::from_millis(100);

    #[test]
    fn replays_replies_in_order() {
        let mut t = ScriptedTransport::new(&[("ATZ\r", "ELM327 v1.5\r\r>"), ("ATE0\r", "OK\r\r>")]);
        t.write(b"ATZ\r").unwrap();
        assert_eq!(t.read_until(b'>', T).unwrap(), b"ELM327 v1.5\r\r>");
        t.write(b"ATE0\r").unwrap();
        assert_eq!(t.read_until(b'>', T).unwrap(), b"OK\r\r>");
        t.assert_finished();
    }

    #[test]
    fn splits_reply_at_delimiter() {
        let mut t = ScriptedTransport::new(&[("0100\r", "SEARCHING...\r41 00\r\r>")]);
        t.write(b"0100\r").unwrap();
        assert_eq!(t.read_until(b'\r', T).unwrap(), b"SEARCHING...\r");
        assert_eq!(t.read_until(b'>', T).unwrap(), b"41 00\r\r>");
    }

    #[test]
    fn reply_without_delimiter_is_a_timeout() {
        let mut t = ScriptedTransport::new(&[("ATZ\r", "ELM32")]);
        t.write(b"ATZ\r").unwrap();
        let got = t.read_until(b'>', T).unwrap();
        assert_eq!(got, b"ELM32");
        assert!(!got.ends_with(b">"));
    }

    #[test]
    #[should_panic(expected = "write does not match recorded request")]
    fn rejects_unexpected_request() {
        let mut t = ScriptedTransport::new(&[("ATZ\r", ">")]);
        t.write(b"ATI\r").unwrap();
    }

    #[test]
    #[should_panic(expected = "not played")]
    fn reports_unplayed_exchanges() {
        ScriptedTransport::new(&[("ATZ\r", ">")]).assert_finished();
    }
}
