//! Adapter session logs in ddt4all's formats, so `tools/elm_traces.py` turns
//! diagally's sessions into replay tests like ddt4all's: every exchange with the
//! adapter (`elm_ddt.txt`) and every request with what came of it (`ecu_ddt.txt`).
//! Times are UTC times of day; ddt4all writes local time.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::Error;
use crate::hex;

/// Size past which a log file starts over.
const MAX_SIZE: u64 = 20 << 20;

pub struct SessionLog {
    exchanges: Box<dyn Write + Send>,
    requests: Box<dyn Write + Send>,
}

impl SessionLog {
    /// Appends to `elm_ddt.txt` and `ecu_ddt.txt` in `dir`, as ddt4all does.
    pub fn in_dir(dir: &Path) -> io::Result<Self> {
        Ok(Self::new(
            open(dir, "elm_ddt.txt")?,
            open(dir, "ecu_ddt.txt")?,
        ))
    }

    pub fn new(
        exchanges: impl Write + Send + 'static,
        requests: impl Write + Send + 'static,
    ) -> Self {
        let mut log = Self {
            exchanges: Box::new(exchanges),
            requests: Box::new(requests),
        };
        log.write_request_line("# TimeStamp;Address;Command;Response;Error");
        log
    }

    /// A section heading, such as ddt4all's "Init CAN".
    pub(super) fn mark(&mut self, what: &str) {
        let rule = "#".repeat(60);
        let time = time_of_day(SystemTime::now());
        self.write_exchange_lines(&format!("{rule}\n# [{time}] {what}\n{rule}"));
    }

    /// One command sent at `at` and the adapter's text in reply.
    pub(super) fn exchange(
        &mut self,
        at: SystemTime,
        command: &str,
        roundtrip: Duration,
        reply: &str,
    ) {
        // ddt4all logs the reply with line breaks for carriage returns, and marks a
        // missing prompt with "TIMEOUT".
        let mut reply = reply.replace('\r', "\n");
        if !reply.contains('>') {
            reply.push_str("TIMEOUT");
        }
        let (time, seconds) = (time_of_day(at), roundtrip.as_secs_f64());
        self.write_exchange_lines(&format!(
            "> [{time}] Request: {command}\n< [{seconds:.3}] Response: {reply}"
        ));
    }

    /// A diagnostic request to the ECU at `address` and what came of it.
    pub(crate) fn request(
        &mut self,
        address: &str,
        payload: &[u8],
        outcome: &Result<Vec<u8>, Error>,
    ) {
        let (reply, error) = match outcome {
            Ok(reply) => (
                reply.iter().map(|b| format!("{b:02X} ")).collect(),
                String::new(),
            ),
            Err(error) => (" ".to_owned(), error.to_string()),
        };
        let time = time_of_day(SystemTime::now());
        let command = hex::upper(payload);
        self.write_request_line(&format!("{time};{address};{command};{reply};{error}"));
    }

    // A log that can't be written must not stop the diagnostics it records.
    fn write_exchange_lines(&mut self, text: &str) {
        let _ = writeln!(self.exchanges, "{text}").and_then(|()| self.exchanges.flush());
    }

    fn write_request_line(&mut self, text: &str) {
        let _ = writeln!(self.requests, "{text}").and_then(|()| self.requests.flush());
    }
}

/// The log file `name` in `dir`, to append to.
pub(crate) fn open(dir: &Path, name: &str) -> io::Result<File> {
    fs::create_dir_all(dir)?;
    let path = dir.join(name);
    // shortcut: a full log starts over and loses older sessions; rotate if they're wanted.
    let full = fs::metadata(&path).is_ok_and(|file| file.len() > MAX_SIZE);
    OpenOptions::new()
        .create(true)
        .write(true)
        .append(!full)
        .truncate(full)
        .open(path)
}

/// "HH:MM:SS.mmm" in UTC.
pub(crate) fn time_of_day(at: SystemTime) -> String {
    let since_epoch = at.duration_since(UNIX_EPOCH).unwrap_or_default();
    let seconds = since_epoch.as_secs() % 86_400;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        since_epoch.subsec_millis()
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// A log destination the test can read back.
    #[derive(Clone, Default)]
    pub(crate) struct Captured(Arc<Mutex<Vec<u8>>>);

    impl Captured {
        pub(crate) fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    impl Write for Captured {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn formats_times_of_day() {
        let at =
            UNIX_EPOCH + Duration::from_millis((8 * 3600 + 13 * 60 + 6) * 1000 + 316 + 86_400_000);
        assert_eq!(time_of_day(at), "08:13:06.316");
    }

    #[test]
    fn writes_ddt4all_formats() {
        let (exchanges, requests) = (Captured::default(), Captured::default());
        let mut log = SessionLog::new(exchanges.clone(), requests.clone());
        log.exchange(
            UNIX_EPOCH,
            "ATI",
            Duration::from_millis(11),
            "ATI\rELM327 v1.5\r\r>",
        );
        log.exchange(UNIX_EPOCH, "023E00", Duration::from_secs(5), "023E00\r");
        log.request(
            "745",
            &[0x22, 0xF1, 0xA0],
            &Ok(vec![0x62, 0xF1, 0xA0, 0x08]),
        );
        log.request("745", &[0x3E, 0x00], &Err(Error::Adapter("NO DATA".into())));

        assert_eq!(
            exchanges.text(),
            "> [00:00:00.000] Request: ATI\n< [0.011] Response: ATI\nELM327 v1.5\n\n>\n\
             > [00:00:00.000] Request: 023E00\n< [5.000] Response: 023E00\nTIMEOUT\n"
        );
        let requests = requests.text();
        let lines: Vec<&str> = requests.lines().collect();
        assert_eq!(lines[0], "# TimeStamp;Address;Command;Response;Error");
        assert!(
            lines[1].ends_with(";745;22F1A0;62 F1 A0 08 ;"),
            "{}",
            lines[1]
        );
        assert!(
            lines[2].ends_with(";745;3E00; ;the adapter reported NO DATA"),
            "{}",
            lines[2]
        );
    }
}
