//! Explicit connection options. Defaults preserve the original wire traffic.
use super::*;

impl<T: Transport> Elm<T> {
    pub fn set_adapter_options(
        &mut self,
        prompt_ms: u16,
        els27_v5: bool,
        host_frames: bool,
    ) -> Result<(), Error> {
        if (host_frames && self.stn_kind() != Some(Kind::IsoTp)) || (els27_v5 && self.is_renolink())
        {
            return Err(Error::Invalid("Unsupported adapter profile".into()));
        }
        self.prompt_timeout = match prompt_ms {
            0 => PROMPT_TIMEOUT,
            1500..=30000 if !self.is_renolink() => Duration::from_millis(prompt_ms.into()),
            _ => return Err(Error::Invalid("Unsupported adapter timeout".into())),
        };
        if els27_v5 {
            self.configure("ATSP6")?;
            self.configure("ATSH81")?;
        }
        self.host_frames = host_frames;
        self.invalidate();
        Ok(())
    }

    pub fn set_can_options(&mut self, timeout_ms: u16, second: bool) -> Result<(), Error> {
        if timeout_ms > 1020 || (second && (self.stn.is_none() || self.is_renolink())) {
            return Err(Error::Invalid("Unsupported adapter settings".into()));
        }
        self.switch_line(second)?;
        self.can_timeout = if timeout_ms == 0 {
            command::NORMAL_REPLY_TIMEOUT.into()
        } else {
            format!("AT ST {:02X}", timeout_ms.div_ceil(4))
        };
        Ok(())
    }

    pub(crate) fn switchable_line(&self) -> Option<bool> {
        (self.stn.is_some() && !self.is_renolink()).then_some(self.second_line)
    }

    pub(crate) fn switch_line(&mut self, second: bool) -> Result<(), Error> {
        if self.second_line == second {
            return Ok(());
        }
        if self.switchable_line().is_none() {
            return Err(Error::UnsupportedService);
        }
        self.invalidate();
        self.looked = None;
        if !matches!(self.car_rate, Rate::Fixed(_)) {
            self.car_rate = Rate::Unknown;
        }
        if second {
            self.configure("STP 53")?;
        }
        self.second_line = second;
        Ok(())
    }

    pub(super) fn protocol_commands(&self, rate: CanBitRate, extended: bool) -> Vec<String> {
        if self.second_line {
            let protocol = if extended { "STP 54" } else { "STP 53" };
            let speed = match rate {
                CanBitRate::Kbps250 => "STPBR 250000",
                CanBitRate::Kbps500 => "STPBR 500000",
            };
            vec![protocol.into(), speed.into()]
        } else {
            vec![can_protocol(rate, extended).into()]
        }
    }

    fn change_speed(
        &mut self,
        baud: u32,
        switch: impl FnOnce(&mut T, u32) -> io::Result<()>,
    ) -> Result<(), Error> {
        if baud == 0 || self.baud == Some(baud) {
            return Ok(());
        }
        if self.is_renolink() || !BAUD_RATES.contains(&baud) {
            return Err(Error::Invalid("Unsupported serial speed".into()));
        }
        if self.stn.is_some() {
            self.configure(&format!("ST SBR {baud}"))?;
            switch(&mut self.transport, baud)?;
            thread::sleep(Duration::from_millis(500));
        } else {
            let divisor = match baud {
                57600 => "45",
                115200 => "23",
                230400 => "11",
                500000 => "08",
                _ => return Err(Error::Invalid("Unsupported serial speed".into())),
            };
            // AT BRD acknowledges at the old speed without a prompt, then
            // sends its banner at the new speed. Confirm only that exact banner.
            let cmd = format!("ATBRD {divisor}");
            self.write_command(&cmd)?;
            let read_line = |link: &mut T| -> io::Result<String> {
                let line = link.read_until(b'\r', PROBE_TIMEOUT)?;
                if !line.ends_with(b"\r") {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                Ok(String::from_utf8_lossy(&line).trim().into())
            };
            let mut ack = read_line(&mut self.transport)?;
            if ack == cmd {
                ack = read_line(&mut self.transport)?;
            }
            if ack != "OK" {
                return Err(Error::Configuration(cmd));
            }
            switch(&mut self.transport, baud)?;
            if !self.identity.starts_with("ELM327")
                || read_line(&mut self.transport)? != self.identity
            {
                return Err(Error::Configuration(cmd));
            }
            self.transport.write(b"\r")?;
            let confirmed = self.transport.read_until(b'>', PROBE_TIMEOUT)?;
            if !confirmed.ends_with(b">")
                || String::from_utf8_lossy(&confirmed)
                    .trim_end_matches('>')
                    .trim()
                    != "OK"
            {
                return Err(Error::Configuration(cmd));
            }
        }
        let reply = self.raw(command::READ_FIRMWARE_ID)?;
        self.ensure_sync()?;
        if elm_line(&reply, command::READ_FIRMWARE_ID).is_none() {
            return Err(Error::Desynchronized);
        }
        self.baud = Some(baud);
        Ok(())
    }
}

impl Elm<Link<Box<dyn SerialPort>>> {
    pub fn open_configured(
        path: &str,
        first: u32,
        speed: u32,
        rts_cts: bool,
        dsr_dtr: bool,
        log: Option<SessionLog>,
    ) -> Result<Self, Error> {
        let mut elm = Self::probe_serial(first, log, |rate| {
            transport::open_serial_with_flow(path, rate, rts_cts, dsr_dtr)
        })?;
        elm.change_speed(speed, |link, baud| {
            link.get_mut().set_baud_rate(baud).map_err(io::Error::from)
        })?;
        Ok(elm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::ScriptedTransport;

    #[test]
    fn verifies_the_new_speed_before_saving_it() {
        for (banner, ok) in [("ELM327 v1.5", true), ("garbled", false)] {
            let exchange = format!("ATBRD 23\rOK\r{banner}\r");
            let mut elm = Elm::new(ScriptedTransport::new(&[
                ("ATBRD 23\r", exchange.as_str()),
                ("\r", "OK\r>"),
                ("ATI\r", "ELM327 v1.5\r>"),
            ]));
            elm.identity = "ELM327 v1.5".into();
            assert_eq!(
                elm.change_speed(115200, |_, rate| {
                    assert_eq!(rate, 115200);
                    Ok(())
                })
                .is_ok(),
                ok
            );
            assert_eq!(elm.baud, ok.then_some(115200));
            if ok {
                elm.transport.assert_finished();
            }
        }
    }

    #[test]
    fn configures_an_explicit_els_profile_and_rejects_stpx_on_plain_adapters() {
        let mut elm = Elm::new(ScriptedTransport::new(&[
            ("ATSP6\r", "OK\r>"),
            ("ATSH81\r", "OK\r>"),
        ]));
        elm.set_adapter_options(4000, true, false).unwrap();
        assert_eq!(elm.prompt_timeout, Duration::from_secs(4));
        assert!(elm.set_adapter_options(0, false, true).is_err());
        elm.transport.assert_finished();
    }

    #[test]
    fn second_line_requires_an_identified_chip_and_an_acknowledgement() {
        let mut elm = Elm::new(ScriptedTransport::new(&[("STP 53\r", "OK\r>")]));
        assert!(elm.set_can_options(200, true).is_err());
        elm.stn = Stn::parse("STN2120 v2.0.1");
        assert!(elm.set_can_options(200, true).is_err());
        elm.stn = Stn::parse("STN1110 v4.2.0");
        elm.set_can_options(200, true).unwrap();
        assert_eq!(elm.switchable_line(), Some(true));
        assert_eq!(elm.can_timeout, "AT ST 32");
        assert_eq!(
            elm.protocol_commands(CanBitRate::Kbps250, true),
            ["STP 54", "STPBR 250000"]
        );
        assert_eq!(
            elm.protocol_commands(CanBitRate::Kbps500, false),
            ["STP 53", "STPBR 500000"]
        );
        elm.confirm_rate(CanBitRate::Kbps250);
        elm.switch_line(false).unwrap();
        assert_eq!(elm.switchable_line(), Some(false));
        assert_eq!(elm.known_rate(), None);
        assert_eq!(elm.can_timeout, "AT ST 32");
        assert_eq!(
            elm.protocol_commands(CanBitRate::Kbps500, false),
            ["AT SP 6"]
        );
        elm.transport.assert_finished();
    }
}
