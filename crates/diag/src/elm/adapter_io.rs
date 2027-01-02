//! Command pacing, prompt synchronization and configuration acknowledgements.
use super::*;

impl<T: Transport> Elm<T> {
    pub(super) fn exchange(&mut self, command: &str) -> Result<Reply, Error> {
        let text = self.raw(command)?;
        let reply = Reply::parse(&text, command);
        // Like ddt4all, frames that came before a missing prompt still count.
        if !text.contains('>') {
            self.invalidate();
            if reply.frames.is_empty() || reply.frames.iter().any(|f| f[0] >> 4 != 0) {
                return Err(Error::Timeout(command.to_owned()));
            }
        }
        Ok(reply)
    }

    pub(crate) fn ensure_sync(&self) -> Result<(), Error> {
        if self.synchronized {
            Ok(())
        } else {
            Err(Error::Desynchronized)
        }
    }
    fn lose_sync(&mut self) {
        self.synchronized = false;
        self.invalidate();
    }

    pub(super) fn invalidate(&mut self) {
        self.bus = Bus::None;
        self.session = None;
        self.flow = Flow::Unknown;
        self.answered = false;
    }

    pub(super) fn configure(&mut self, command: &str) -> Result<(), Error> {
        if !self.ack(command)? {
            return Err(Error::Configuration(command.into()));
        }
        Ok(())
    }
    /// Only a clean question mark permits an optional STN feature fallback.
    pub(super) fn ack(&mut self, command: &str) -> Result<bool, Error> {
        let text = self.raw(command)?;
        let lines = reply_lines(&text, command).collect::<Vec<_>>();
        if text.trim_end().ends_with('>') && lines.len() == 1 {
            if lines[0] == "OK"
                || (command == command::WARM_START
                    && (lines[0].starts_with("ELM327") || lines[0].starts_with("OBDII")))
            {
                return Ok(true);
            }
            if lines[0] == "?" {
                self.invalidate();
                return Ok(false);
            }
        }
        self.invalidate();
        Err(Error::Configuration(command.into()))
    }

    pub(super) fn raw(&mut self, command: &str) -> Result<String, Error> {
        self.ensure_sync()?;
        let reply = self.raw_within(command, self.prompt_timeout)?;
        if !reply.trim_end().ends_with('>') {
            self.lose_sync()
        }
        Ok(reply)
    }

    // A space interrupts AT MA without starting another command.
    pub(super) fn stop_monitor(&mut self) -> Result<Vec<u8>, Error> {
        let result = self
            .transport
            .write(b" ")
            .and_then(|()| self.transport.read_until(b'>', PROMPT_TIMEOUT));
        match result {
            Ok(bytes) if bytes.ends_with(b">") => Ok(bytes),
            other => {
                self.lose_sync();
                other?;
                Err(Error::Configuration("stop monitor".into()))
            }
        }
    }

    pub(super) fn write_command(&mut self, command: &str) -> io::Result<()> {
        if (self.is_renolink()
            || (self.identity.is_empty()
                && matches!(
                    command,
                    command::RESET_ADAPTER
                        | command::READ_FIRMWARE_ID
                        | command::READ_ADAPTER_DESCRIPTION
                ))
            || matches!(
                command,
                command::READ_STN_FIRMWARE_ID | command::READ_STN_HARDWARE_ID
            ))
            && let Some(wait) = renolink::SETTLE.checked_sub(self.last_command.elapsed())
        {
            thread::sleep(wait);
        }
        self.transport.write(format!("{command}\r").as_bytes())
    }

    pub(super) fn raw_within(&mut self, command: &str, timeout: Duration) -> Result<String, Error> {
        let (sent_at, started) = (SystemTime::now(), Instant::now());
        let result = self
            .write_command(command)
            .and_then(|()| self.transport.read_until(b'>', timeout));
        let reply = match result {
            Ok(bytes) => bytes,
            Err(e) => {
                self.lose_sync();
                self.mark(&format!("{command} failed: {e}"));
                return Err(e.into());
            }
        };
        self.last_command = Instant::now();
        let roundtrip = started.elapsed();
        let reply = String::from_utf8_lossy(&reply).into_owned();
        let before = self.activity.no_data;
        self.activity.record(command, &reply);
        if self.activity.no_data > before {
            self.activity.no_data_time += roundtrip;
        }
        if let Some(file) = &mut self.macro_log {
            use std::io::Write;
            let _ = writeln!(file, "> {command}\n< {reply}");
        }
        if let Some(log) = &mut self.log {
            log.exchange(sent_at, command, roundtrip, &reply);
        }
        Ok(reply)
    }
}
