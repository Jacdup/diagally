//! STN chips, behind OBDLink adapters and other STN-based ones: detection, and
//! ISO-TP done by the chip, so a request is one `STPX` command and its reply one
//! line. Port of ddt4all's STN support (`ELM.__init__`, `init_can`,
//! `set_can_addr`, `send_can_cfc_caf`).

use std::thread;

use super::{Error, PROBE_TIMEOUT, Reply, renolink, reply_lines};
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
        let chip = words
            .find(|w| w.starts_with("STN") && w[3..].starts_with(|c: char| c.is_ascii_digit()))?;
        let version = words.next()?.strip_prefix(['v', 'V'])?;
        let mut parts = version.split('.').map(|p| p.parse::<u32>().ok());
        let firmware = (
            parts.next()??,
            parts.next().flatten().unwrap_or(0),
            parts.next().flatten().unwrap_or(0),
        );
        let uart_buffer = if chip.starts_with("STN2") {
            0x3FF
        } else {
            0x1FF
        };
        let kind = if (firmware.0, firmware.1) >= STPX_FIRMWARE {
            Kind::IsoTp
        } else if chip.starts_with("STN2") {
            // No such chip is genuine: ScanTool's oldest firmware for one is 4.5.
            Kind::Renolink
        } else {
            Kind::Plain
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
        // A garbled STI would have the Renolink cable pass for a plain ELM327, and
        // ECUs get misframed requests.
        thread::sleep(renolink::SETTLE);
        let sti = self.raw_within("STI", PROBE_TIMEOUT)?;
        let Some(stn) = reply_lines(&sti, "STI").find_map(Stn::parse) else {
            return Ok(());
        };
        let device = self.raw_within("STDI", PROBE_TIMEOUT)?;
        let name = reply_lines(&device, "STDI")
            .find(|line| !line.contains('?'))
            .unwrap_or(&self.identity)
            .to_owned();
        let (major, minor, patch) = stn.firmware;
        self.identity = format!("{name} ({} v{major}.{minor}.{patch})", stn.chip);
        // With STPX the full fault list comes through (ddt4all `send_cmd`).
        self.mask_fault_reads = stn.kind != Kind::IsoTp;
        self.stn = Some(stn);
        Ok(())
    }

    pub(super) fn stn_kind(&self) -> Option<Kind> {
        self.stn.as_ref().map(|stn| stn.kind)
    }

    pub(super) fn stn_isotp(&self) -> bool {
        self.stn_kind() == Some(Kind::IsoTp)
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
        let data = hex::upper(payload);
        let command = format!("STPX D:{data},R:1");
        let uart_buffer = self.stn.as_ref().map_or(0, |stn| stn.uart_buffer);
        let (text, echo) = if command.len() > uart_buffer {
            let length = format!("STPX L:{},R:1", payload.len());
            let ready = self.raw(&length)?;
            if !ready.contains("DATA>") {
                return Err(Reply::parse(&ready, &length).error());
            }
            (self.raw(&data)?, data)
        } else {
            (self.raw(&command)?, command)
        };
        let reply = Reply::parse(&text, &echo);
        match reply.frames.last() {
            Some(message) => Ok(message.clone()),
            None if !text.contains('>') => Err(Error::Timeout(echo)),
            None => Err(reply.error()),
        }
    }
}
