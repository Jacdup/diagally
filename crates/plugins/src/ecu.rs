//! What a plugin may do with its ECU: start sessions, send its definition's
//! requests by name, and read raw replies. Writes need Expert mode, as
//! everywhere in diagally.

use std::collections::BTreeMap;

use diag::db::{EcuFile, Protocol};
use diag::elm;
use diag::proto::NegativeResponse;
use diag::session::{self, Adapter};

pub use diag::session::Error;

pub struct Ecu<'a> {
    adapter: &'a mut dyn Adapter,
    file: &'a EcuFile,
    expert: bool,
    connected: bool,
}

impl<'a> Ecu<'a> {
    pub fn new(adapter: &'a mut dyn Adapter, file: &'a EcuFile, expert: bool) -> Self {
        Self {
            adapter,
            file,
            expert,
            connected: false,
        }
    }

    /// CAN setup alone only configures the adapter. Even a matching refusal
    /// proves that a target is present, but it never authorizes an action.
    pub fn verify_connection(&mut self) -> Result<(), Error> {
        self.connect()?;
        if self.file.obd.protocol == Protocol::Can && self.adapter.obd_rate().is_ok() {
            let request = &[0x10, 0xc0];
            for _ in 0..2 {
                match self
                    .adapter
                    .start_session(request)
                    .and_then(|r| elm::validate(request, r))
                {
                    Ok(_) => return Ok(()),
                    Err(error) if error.requires_reconnect() => return Err(error.into()),
                    Err(_) => {}
                }
            }
            return Err(elm::Error::Adapter("ECU did not respond".into()).into());
        }
        Ok(())
    }

    /// Starts the diagnostic session that `request` opens, with `inputs`; the
    /// adapter keeps it alive.
    pub fn session(&mut self, request: &str, inputs: &[(&str, &str)]) -> Result<(), Error> {
        let bytes = self.bytes(request, inputs)?;
        self.connect()?;
        session::allowed(&bytes, self.expert)?;
        let reply = elm::validate(&bytes, self.adapter.start_session(&bytes)?)?;
        match NegativeResponse::parse(&reply) {
            Some(negative) => Err(Error::Refused(negative)),
            None => Ok(()),
        }
    }

    /// Sends `request` with `inputs`; its reply's values by data name.
    pub fn send(
        &mut self,
        request: &str,
        inputs: &[(&str, &str)],
    ) -> Result<BTreeMap<String, Option<String>>, Error> {
        let reply = self.reply(&self.bytes(request, inputs)?)?;
        let request = self.file.request(request).expect("built from it");
        Ok(self.file.decode_response(request, &reply))
    }

    /// The raw reply to `request`, for replies no data describes.
    pub fn raw(&mut self, request: &str) -> Result<Vec<u8>, Error> {
        let bytes = self.bytes(request, &[])?;
        self.reply(&bytes)
    }

    fn bytes(&self, request: &str, inputs: &[(&str, &str)]) -> Result<Vec<u8>, Error> {
        let request = self
            .file
            .request(request)
            .ok_or_else(|| Error::Missing(format!("request {request:?}")))?;
        Ok(self.file.build_request(request, inputs)?)
    }

    fn reply(&mut self, bytes: &[u8]) -> Result<Vec<u8>, Error> {
        session::allowed(bytes, self.expert)?;
        self.connect()?;
        let reply = elm::validate(bytes, self.adapter.request(bytes)?)?;
        match NegativeResponse::parse(&reply) {
            Some(negative) => Err(Error::Refused(negative)),
            None => Ok(reply),
        }
    }

    /// Connects on first use, so actions that send nothing don't touch the bus.
    fn connect(&mut self) -> Result<(), Error> {
        if !self.connected {
            session::connect(self.adapter, &self.file.obd)?;
            self.connected = true;
        }
        Ok(())
    }
}
