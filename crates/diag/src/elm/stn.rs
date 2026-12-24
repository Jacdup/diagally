//! STN chips, behind OBDLink adapters and other STN-based ones: detection, and
//! ISO-TP done by the chip, so a request is one `STPX` command and its reply one
//! line. Port of ddt4all's STN support (`ELM.__init__`, `init_can`,
//! `set_can_addr`, `send_can_cfc_caf`).

use super::{Error, PROBE_TIMEOUT, Reply, command, reply_lines};
use crate::hex;
use crate::transport::Transport;

/// Firmware from which ddt4all sends requests with STPX (`opt_stpx_full`).
const STPX_FIRMWARE: (u32, u32) = (4, 2);

/// How an STN chip is driven.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// It does ISO-TP, and requests go out as STPX.
    IsoTp,
    /// Like a plain ELM327, as in ddt4all: its firmware is older, or it refused a
    /// command of the above.
    Plain,
    /// The OBDLink SX copy sold for Renolink (`renolink`).
    Renolink,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stn {
    /// e.g. "STN1110".
    chip: String,
    firmware: (u32, u32, u32),
    /// Longest command line the chip takes (ddt4all `elm_uart_buffer_size`).
    uart_buffer: usize,
    pub(super) kind: Kind,
}

impl Stn {
    /// From the reply to `STI`, e.g. "STN1110 v4.2.0".
    pub(super) fn parse(sti: &str) -> Option<Self> {
        let mut words = sti.split_whitespace();
        let chip = words.next()?;
        if chip.len() != 7
            || !chip
                .strip_prefix("STN")?
                .bytes()
                .all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let version = words.next()?.strip_prefix(['v', 'V'])?;
        let mut parts = version.split('.');
        let firmware = (
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
            parts.next()?.parse().ok()?,
        );
        if words.next().is_some() || parts.next().is_some() {
            return None;
        }
        let uart_buffer = if chip.starts_with("STN2") {
            0x3FF
        } else {
            0x1FF
        };
        let kind = if (firmware.0, firmware.1) >= STPX_FIRMWARE {
            Kind::IsoTp
        } else if chip == "STN2120" && firmware == (2, 0, 1) {
            Kind::Renolink
        } else if chip == "STN1110" {
            Kind::Plain
        } else {
            return None;
        };
        Some(Self {
            chip: chip.to_owned(),
            firmware,
            uart_buffer,
            kind,
        })
    }
}

impl<T: Transport> super::Elm<T> {
    /// Asks the adapter whether it is STN-based; if so, names it as the chip does,
    /// e.g. "OBDLink SX r4.2 (STN1110 v4.2.0)". A plain ELM327 answers "?".
    pub(super) fn detect_stn(&mut self) -> Result<(), Error> {
        let sti = self.identity_line(command::READ_STN_FIRMWARE_ID)?;
        if self.identity_line(command::READ_STN_FIRMWARE_ID)? != sti {
            return Err(Error::Configuration("inconsistent STI".into()));
        }
        if sti == "?" {
            return Ok(());
        }
        let stn = Stn::parse(&sti).ok_or(Error::Configuration(sti))?;
        let mut name = self.identity_line(command::READ_STN_HARDWARE_ID)?;
        if stn.kind == Kind::Renolink && name != "OBDLink SX r4.3.1" {
            return Err(Error::Configuration(name));
        }
        if name == "?" {
            name = self.identity.clone()
        }
        let (major, minor, patch) = stn.firmware;
        self.identity = format!("{name} ({} v{major}.{minor}.{patch})", stn.chip);
        // With STPX the full fault list comes through (ddt4all `send_cmd`).
        self.mask_fault_reads = stn.kind != Kind::IsoTp;
        self.stn = Some(stn);
        Ok(())
    }

    fn identity_line(&mut self, command: &str) -> Result<String, Error> {
        let text = self.raw_within(command, PROBE_TIMEOUT)?;
        let lines = reply_lines(&text, command).collect::<Vec<_>>();
        if !text.trim_end().ends_with('>') || lines.len() != 1 {
            return Err(Error::Configuration(command.into()));
        }
        Ok(lines[0].into())
    }
    pub(super) fn stn_kind(&self) -> Option<Kind> {
        self.stn.as_ref().map(|stn| stn.kind)
    }

    pub(super) fn stn_isotp(&self) -> bool {
        !self.host_frames && self.stn_kind() == Some(Kind::IsoTp)
    }

    /// Back to handling ISO-TP as on a plain ELM327, for good: reconnects the bus
    /// that way, keeping the session to keep alive.
    pub(super) fn stop_stn_isotp(&mut self) -> Result<(), Error> {
        if let Some(stn) = &mut self.stn {
            stn.kind = Kind::Plain;
        }
        self.mask_fault_reads = true;
        self.reconnect_can()
    }

    /// A request the chip frames and whose reply it reassembles: one line of
    /// payload, the last if a "response pending" came first. A command too long
    /// for the chip's UART buffer goes as its length, then the data at "DATA>".
    pub(super) fn stn_request(&mut self, payload: &[u8]) -> Result<Vec<u8>, Error> {
        self.stn_exchange(payload, payload)
    }
    pub(super) fn stn_exchange(
        &mut self,
        payload: &[u8],
        request: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let data = hex::upper(payload);
        let command = format!("STPX D:{data},R:1");
        let uart_buffer = self.stn.as_ref().map_or(0, |stn| stn.uart_buffer);
        let direct = command.len() <= uart_buffer;
        let (text, echo) = if !direct {
            let length = format!("STPX L:{},R:1", payload.len());
            let ready = self.raw(&length)?;
            if !ready.trim_end().ends_with("DATA>")
                || reply_lines(&ready, &length).collect::<Vec<_>>() != ["DATA"]
            {
                self.invalidate();
                return Err(Error::Configuration(length));
            }
            (self.raw(&data)?, data)
        } else {
            (self.raw(&command)?, command)
        };
        let reply = Reply::parse(&text, &echo);
        if !text.trim_end().ends_with('>') {
            self.invalidate();
            return Err(Error::Timeout(echo));
        }
        if direct && reply.frames.is_empty() && reply.notes == ["?"] {
            return Err(Error::StpxUnsupported);
        }
        if reply.frames.is_empty() {
            return Err(reply.error());
        }
        super::select_reply(request, reply.frames)
    }
}
