//! Byte link to a diagnostic adapter (serial, Bluetooth-serial or TCP).
//!
//! The ELM driver talks only to this trait, so tests can replay recorded
//! adapter sessions without hardware.

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

pub use serialport::{SerialPort, SerialPortInfo, SerialPortType};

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

/// How often a blocked read wakes up to check its deadline.
const POLL: Duration = Duration::from_millis(20);

/// A `Transport` over a byte stream whose reads time out after `POLL`.
pub struct Link<S> {
    stream: S,
    before_write: fn(&mut S) -> io::Result<()>,
    flush_after_write: bool,
    /// Received but not yet returned.
    pending: Vec<u8>,
}

impl<S> Link<S> {
    pub(crate) fn get_mut(&mut self) -> &mut S {
        &mut self.stream
    }

    pub fn get_ref(&self) -> &S {
        &self.stream
    }
}

impl<S: Read + Write> Link<S> {
    pub fn new(stream: S) -> Self {
        Self {
            stream,
            before_write: |_| Ok(()),
            flush_after_write: true,
            pending: Vec::new(),
        }
    }

    fn serial(stream: S) -> Self {
        Self {
            // Windows COM writes have a timeout. FlushFileBuffers can wait
            // indefinitely for flow control and prevent the port from closing.
            flush_after_write: !cfg!(windows),
            ..Self::new(stream)
        }
    }
}

impl<S: Read + Write> Transport for Link<S> {
    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        // Late output from an earlier command must not pass for this one's reply.
        self.pending.clear();
        (self.before_write)(&mut self.stream)?;
        self.stream.write_all(data)?;
        if self.flush_after_write {
            self.stream.flush()?;
        }
        Ok(())
    }

    fn read_until(&mut self, delim: u8, timeout: Duration) -> io::Result<Vec<u8>> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(end) = self.pending.iter().position(|&b| b == delim) {
                let rest = self.pending.split_off(end + 1);
                return Ok(std::mem::replace(&mut self.pending, rest));
            }
            if Instant::now() >= deadline {
                return Ok(std::mem::take(&mut self.pending));
            }
            let mut buf = [0; 256];
            match self.stream.read(&mut buf) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => self.pending.extend_from_slice(&buf[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(e),
            }
        }
    }
}

/// Opens a serial port: a USB adapter, or a paired Bluetooth adapter's serial port.
pub fn open_serial(path: &str, baud_rate: u32) -> io::Result<Link<Box<dyn SerialPort>>> {
    open_serial_with_flow(path, baud_rate, false, false)
}

pub fn open_serial_with_flow(
    path: &str,
    baud_rate: u32,
    rts_cts: bool,
    dsr_dtr: bool,
) -> io::Result<Link<Box<dyn SerialPort>>> {
    let port = serialport::new(path, baud_rate)
        .flow_control(if rts_cts {
            serialport::FlowControl::Hardware
        } else {
            serialport::FlowControl::None
        })
        .timeout(POLL)
        .open()
        .map_err(|e| {
            // Windows serialport strips the OS code from SetCommState errors.
            // Missing ports and access denied have a separate NoDevice kind.
            #[cfg(windows)]
            if e.kind() == serialport::ErrorKind::Io(io::ErrorKind::Other) {
                return io::Error::new(io::ErrorKind::Unsupported, e);
            }
            io::Error::from(e)
        })?;
    let mut link = Link::serial(port);
    if dsr_dtr {
        link.stream.write_data_terminal_ready(true)?;
        link.before_write = |port| {
            let start = Instant::now();
            while !port.read_data_set_ready()? {
                if start.elapsed() >= Duration::from_secs(2) {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                std::thread::sleep(POLL);
            }
            Ok(())
        };
    }
    Ok(link)
}

/// Serial ports to pick from, with whether each is USB or Bluetooth when the
/// system says.
pub fn serial_ports() -> Vec<SerialPortInfo> {
    serialport::available_ports().unwrap_or_default()
}

/// Opens a WiFi adapter, usually at 192.168.0.10:35000.
pub fn open_tcp(address: &str) -> io::Result<Link<Tcp>> {
    Tcp::connect(address).map(Link::new)
}

/// A WiFi adapter's connection. Like ddt4all, it reconnects before writing after
/// 4 s of silence, because WiFi adapters drop idle connections.
pub struct Tcp {
    address: SocketAddr,
    stream: TcpStream,
    last_used: Instant,
    idle_limit: Duration,
}

impl Tcp {
    pub fn connect(address: &str) -> io::Result<Self> {
        let address = address
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no address"))?;
        Ok(Self {
            address,
            stream: Self::open(address)?,
            last_used: Instant::now(),
            idle_limit: Duration::from_secs(4),
        })
    }

    fn open(address: SocketAddr) -> io::Result<TcpStream> {
        let stream = TcpStream::connect_timeout(&address, Duration::from_secs(10))?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(POLL))?;
        Ok(stream)
    }
}

impl Read for Tcp {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.stream.read(buf)?;
        self.last_used = Instant::now();
        Ok(n)
    }
}

impl Write for Tcp {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.last_used.elapsed() > self.idle_limit {
            self.stream = Self::open(self.address)?;
        }
        let n = self.stream.write(buf)?;
        self.last_used = Instant::now();
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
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
    use std::collections::VecDeque;
    use std::net::TcpListener;

    use super::*;

    const T: Duration = Duration::from_millis(100);

    /// A stream handing out one chunk per read, then timing out.
    #[derive(Default)]
    struct Chunks {
        chunks: VecDeque<Vec<u8>>,
        written: Vec<u8>,
        flush_error: Option<io::ErrorKind>,
    }

    impl Chunks {
        fn link(chunks: &[&str]) -> Link<Chunks> {
            let chunks = chunks.iter().map(|c| c.as_bytes().to_vec()).collect();
            Link::new(Chunks {
                chunks,
                ..Chunks::default()
            })
        }
    }

    impl Read for Chunks {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let chunk = self.chunks.pop_front().ok_or(io::ErrorKind::TimedOut)?;
            buf[..chunk.len()].copy_from_slice(&chunk);
            Ok(chunk.len())
        }
    }

    impl Write for Chunks {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.written.extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            self.flush_error.map_or(Ok(()), |kind| Err(kind.into()))
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_serial_uses_timed_writes_without_an_unbounded_flush() {
        let stream = || Chunks {
            flush_error: Some(io::ErrorKind::TimedOut),
            ..Chunks::default()
        };
        let mut serial = Link::serial(stream());
        serial.write(b"ATI\r").unwrap();
        assert_eq!(serial.stream.written, b"ATI\r");

        let error = Link::new(stream()).write(b"ATI\r").unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    }

    #[test]
    fn link_reads_across_chunks_and_keeps_the_rest() {
        let mut link = Chunks::link(&["ELM3", "27\r\r>NEXT", ">"]);
        assert_eq!(link.read_until(b'>', T).unwrap(), b"ELM327\r\r>");
        assert_eq!(link.read_until(b'>', T).unwrap(), b"NEXT>");
    }

    #[test]
    fn link_times_out_with_partial_data() {
        let mut link = Chunks::link(&["AT"]);
        assert_eq!(
            link.read_until(b'>', Duration::from_millis(30)).unwrap(),
            b"AT"
        );
    }

    #[test]
    fn link_write_discards_late_output() {
        let mut link = Chunks::link(&["OK\r>late"]);
        assert_eq!(link.read_until(b'>', T).unwrap(), b"OK\r>");
        link.write(b"ATI\r").unwrap();
        link.stream.chunks.push_back(b"ELM327>".to_vec());
        assert_eq!(link.read_until(b'>', T).unwrap(), b"ELM327>");
        assert_eq!(link.stream.written, b"ATI\r");
    }

    #[test]
    fn link_reports_a_closed_stream() {
        let mut link = Chunks::link(&[""]);
        let error = link.read_until(b'>', T).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }

    fn received(listener: &TcpListener) -> Vec<u8> {
        let (mut connection, _) = listener.accept().unwrap();
        connection.set_read_timeout(Some(T)).unwrap();
        let mut data = Vec::new();
        let _ = connection.read_to_end(&mut data);
        data
    }

    #[test]
    fn tcp_keeps_a_busy_connection() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut tcp = Tcp::connect(&listener.local_addr().unwrap().to_string()).unwrap();
        tcp.write_all(b"A").unwrap();
        tcp.write_all(b"B").unwrap();
        drop(tcp);
        assert_eq!(received(&listener), b"AB");
    }

    #[test]
    fn tcp_reconnects_after_silence() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut tcp = Tcp::connect(&listener.local_addr().unwrap().to_string()).unwrap();
        tcp.idle_limit = Duration::from_millis(1);
        tcp.write_all(b"A").unwrap();
        std::thread::sleep(Duration::from_millis(5));
        tcp.write_all(b"B").unwrap();
        drop(tcp);
        assert_eq!(received(&listener), b"A");
        assert_eq!(received(&listener), b"B");
    }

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
