//! A successful ordinary read applies to one physical route for this connection.
//! Scans, session setup and tester-present traffic never grant write access.
use super::*;
use crate::{identification, obd};
use sha2::{Digest, Sha256};

pub(super) struct ReadUnit {
    target: Found,
    pub(super) fingerprint: Option<String>,
}

impl Found {
    fn same_route(&self, other: &Self) -> bool {
        self.bus == other.bus
            && self.address.eq_ignore_ascii_case(&other.address)
            && match (&self.can_route, &other.can_route) {
                (Some(a), Some(b)) => {
                    a.tx.eq_ignore_ascii_case(&b.tx) && a.rx.eq_ignore_ascii_case(&b.rx)
                }
                (None, None) => true,
                _ => false,
            }
    }

    pub(super) fn from_route(obd: &Obd) -> Self {
        Self {
            bus: obd.protocol,
            address: obd.address.clone(),
            can_route: (obd.protocol == Protocol::Can).then(|| CanRoute {
                tx: obd.send_id.clone(),
                rx: obd.recv_id.clone(),
            }),
            ident: AutoIdent::default(),
            definition: None,
        }
    }
}

impl connection::Connection {
    pub(super) fn require_read(&self, target: &Found) -> Result<&ReadUnit, elm::Error> {
        self.reads
            .iter()
            .find(|unit| unit.target.same_route(target))
            .ok_or(elm::Error::UnverifiedTarget)
    }

    pub(super) fn record_read(&mut self, target: &Found, vin: Option<String>) {
        let fingerprint = vin.map(|value| hex::lower(&Sha256::digest(value.as_bytes())));
        if let Some(unit) = self.reads.iter_mut().find(|u| u.target.same_route(target)) {
            if fingerprint.is_some() {
                unit.fingerprint = fingerprint;
            }
        } else {
            self.reads.push(ReadUnit {
                target: target.clone(),
                fingerprint,
            });
        }
    }

    pub(super) fn record_reply(&mut self, target: &Found, request: &[u8], reply: &[u8]) {
        let header = match request {
            [0x21 | 0x1a, _, ..] => 2,
            [0x22, _, _, ..] => 3,
            [0x23 | 0x12, _, ..] | [0x17 | 0x18, ..] => 1,
            [0x19, _, ..] => 2,
            [0x33, _] if target.bus == Protocol::Iso8 => 2,
            _ => return,
        };
        if reply.len() <= header || reply[0] == 0x7f || !elm::answers(request, reply) {
            return;
        }
        // Use a VIN only when it was already read. Never ask for one here.
        let vin = if request == [0x22, 0xf1, 0x90] {
            identification::parse_vin(&reply[3..])
        } else {
            None
        };
        self.record_read(target, vin);
    }
}

pub(super) fn changes_unit(request: &[u8], bus: Protocol) -> bool {
    request.first().is_some_and(|s| !SAFE_SERVICES.contains(s))
        && !(matches!(request, [0x33, _]) && bus == Protocol::Iso8)
}

impl<A: Adapter> Session<A> {
    /// Utilities must establish their route independently of the open editor.
    pub fn run_utility<T>(
        &mut self,
        source: UtilitySource<'_>,
        job: impl FnOnce(&mut dyn Adapter) -> T,
    ) -> T {
        self.forget_target();
        job(&mut Utility {
            session: self,
            source,
            target: None,
            emissions: false,
        })
    }
}

/// A plugin is bound to its open file. Macros can switch units, so look up
/// names from the selected target of each change, never from the editor.
pub enum UtilitySource<'a> {
    Plugin(&'a str, &'a EcuFile),
    Macro(&'a mut dyn FnMut(&str) -> Option<EcuFile>),
}

struct Utility<'session, 'source, A> {
    session: &'session mut Session<A>,
    source: UtilitySource<'source>,
    target: Option<Found>,
    emissions: bool,
}

impl<A: Adapter> Utility<'_, '_, A> {
    fn select(&mut self, address: &str, bus: Protocol, route: Option<CanRoute>) {
        let route = Found {
            address: address.into(),
            bus,
            can_route: route,
            definition: None,
            ident: AutoIdent::default(),
        };
        let mut target = self
            .session
            .discovered()
            .iter()
            .find(|f| f.same_route(&route))
            .cloned()
            .unwrap_or(route);
        if let UtilitySource::Plugin(href, _) = &self.source {
            target.definition = Some(((*href).into(), Match::Chosen));
        }
        self.target = Some(target);
    }
}

impl<A: Adapter> Adapter for Utility<'_, '_, A> {
    fn connect_can(
        &mut self,
        address: &str,
        tx: &str,
        rx: &str,
        rate: Option<CanBitRate>,
    ) -> Result<(), elm::Error> {
        self.target = None;
        self.emissions = false;
        self.session.adapter.connect_can(address, tx, rx, rate)?;
        self.emissions =
            matches!(self.source, UtilitySource::Macro(_)) && obd::physical_route(tx, rx);
        self.select(
            address,
            Protocol::Can,
            Some(CanRoute {
                tx: tx.into(),
                rx: rx.into(),
            }),
        );
        Ok(())
    }

    fn connect_kline(&mut self, address: &str, init: KLineInit) -> Result<(), elm::Error> {
        self.target = None;
        self.emissions = false;
        self.session.adapter.connect_kline(address, init)?;
        let bus = match init {
            KLineInit::Slow | KLineInit::Fast => Protocol::Kwp2000,
            _ => Protocol::Iso8,
        };
        self.select(address, bus, None);
        Ok(())
    }

    fn connect_doip(&mut self, address: &str) -> Result<(), elm::Error> {
        self.target = None;
        self.emissions = false;
        self.session.adapter.connect_doip(address)?;
        self.select(address, Protocol::Doip, None);
        Ok(())
    }

    fn start_session(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        check_session(request).map_err(|_| elm::Error::UnverifiedTarget)?;
        self.session.adapter.start_session(request)
    }

    fn request(&mut self, request: &[u8]) -> Result<Vec<u8>, elm::Error> {
        allowed(request, self.session.expert).map_err(|_| elm::Error::UnverifiedTarget)?;
        let emissions_read = self.emissions
            && match request {
                [0x01, pids @ ..] => (1..=6).contains(&pids.len()),
                [0x02, _, _] | [0x03 | 0x07 | 0x0a] | [0x06 | 0x09, _] => true,
                _ => false,
            };
        let found = self.target.as_ref().ok_or(elm::Error::UnverifiedTarget)?;
        // Standard clearing goes through the confirmed list in clear_obd.
        if request[0] == obd::CLEAR {
            return Err(elm::Error::UnverifiedTarget);
        }
        if !emissions_read && changes_unit(request, found.bus) {
            self.session.connection.require_read(found)?;
            if backup::configuration(request) && self.session.backup.is_some() {
                let loaded;
                let file = match &mut self.source {
                    UtilitySource::Plugin(_, file) => Some(*file),
                    UtilitySource::Macro(load) => {
                        loaded = found.definition.as_ref().and_then(|(href, _)| load(href));
                        loaded.as_ref()
                    }
                };
                self.session
                    .offer_backup(found, &[request], backup::Source::Utility(file))?;
            }
            self.session.write_attempted = true;
        }
        let reply = self.session.adapter.request(request)?;
        if emissions_read {
            if reply.len() > 1
                && elm::answers(request, &reply)
                && reply[0] != 0x7f
                && (matches!(request, [0x03 | 0x07 | 0x0a])
                    || (reply.len() > 2 && reply[1] == request[1]))
            {
                self.session.connection.record_read(found, None);
            }
        } else {
            self.session.connection.record_reply(found, request, &reply);
        }
        Ok(reply)
    }

    fn command(&mut self, line: &str) -> Result<String, elm::Error> {
        let query = elm::status_query(line).ok_or(elm::Error::UnverifiedTarget)?;
        self.session.adapter.command(&query)
    }

    fn log_macro(&mut self, file: Option<std::fs::File>) {
        self.session.adapter.log_macro(file);
    }
}
