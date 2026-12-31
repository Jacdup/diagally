//! Live evidence belongs to one connection. It never goes into saved cars.
use super::*;
use crate::{identification, obd};
use std::time::Instant;

pub(super) const WINDOW: Duration = Duration::from_secs(300);

pub(super) struct Verified {
    pub(super) found: Found,
    pub(super) vin: String,
    pub(super) checked: Instant,
}

// Discovery accepts prefixes and empty fields. A change needs every field
// in full. Ignore only trailing space, zero and FF padding on wire fields.
fn complete_match(known: &AutoIdent, live: &AutoIdent) -> bool {
    [
        (&known.diagnostic_version, &live.diagnostic_version),
        (&known.supplier_code, &live.supplier_code),
        (&known.soft_version, &live.soft_version),
        (&known.version, &live.version),
    ]
    .into_iter()
    .all(|(expected, actual)| {
        let padding = [' ', '\0', '\u{ff}'];
        let expected = expected.trim_end_matches(padding);
        !expected.is_empty() && expected == actual.trim_end_matches(padding)
    })
}

impl<A: Adapter> Session<A> {
    pub(super) fn scan_identity<R>(
        &mut self,
        db: &Database<R>,
        found: &Found,
    ) -> Result<Option<Verified>, Error> {
        let Some((href, Match::Exact)) = &found.definition else {
            return Ok(None);
        };
        // The database also matches definitions from *other* addresses.
        let mut matching = db.ecus.iter().filter(|(_, entry)| {
            entry.protocol == found.bus
                && entry.address.eq_ignore_ascii_case(&found.address)
                && entry
                    .autoidents
                    .iter()
                    .any(|known| complete_match(known, &found.ident))
        });
        if matching.next().map(|(name, _)| name) != Some(href) || matching.next().is_some() {
            return Ok(None);
        }
        let checked = Instant::now();
        Ok(
            identification::uds_vin(&mut self.adapter, checked + identification::READ_BUDGET)?.map(
                |vin| Verified {
                    found: found.clone(),
                    vin,
                    checked,
                },
            ),
        )
    }

    pub fn recently_verified(&self, found: &Found) -> bool {
        self.connection
            .verified
            .iter()
            .any(|v| v.found == *found && v.checked.elapsed() < WINDOW)
    }

    pub(super) fn requires_verification(&self, request: &[u8]) -> Result<bool, Error> {
        Ok(!SAFE_SERVICES.contains(&request[0])
            && !(matches!(request, [0x33, _])
                && self.open_ecu()?.file.obd.protocol == Protocol::Iso8))
    }

    // Stay in the caller's diagnostic session. A read, opening a screen or
    // confirming a prompt must never extend the original scan's lifetime.
    pub(super) fn verify_change(
        &mut self,
        found: &Found,
        request: &[u8],
    ) -> Result<String, elm::Error> {
        let denied = elm::Error::UnverifiedTarget;
        // Standard clearing is only available through the confirmed OBD set.
        if request.first() == Some(&obd::CLEAR) || !self.recently_verified(found) {
            return Err(denied);
        }
        let vin = identification::uds_vin(
            &mut self.adapter,
            Instant::now() + identification::READ_BUDGET,
        )?;
        let ident = match self.read_uds_ident() {
            Ok(None) => self
                .probe(&[0x21, 0x80])
                .map(|r| r.as_deref().and_then(kwp_ident)),
            other => other,
        }
        .map_err(|e| match e {
            Error::Adapter(e) => e,
            _ => elm::Error::UnverifiedTarget,
        })?;
        if ident.as_ref() != Some(&found.ident)
            || !self.connection.verified.iter().any(|v| {
                v.found == *found && Some(&v.vin) == vin.as_ref() && v.checked.elapsed() < WINDOW
            })
        {
            self.connection.verified.clear();
            self.connection.pending = None;
            return Err(denied);
        }
        vin.ok_or(denied)
    }

    /// Plugins select a definition. A macro must establish its own physical
    /// route before it can change anything, even when an editor is open.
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
/// names from the exact target of each change, never from the editor.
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
        self.target = self
            .session
            .discovered()
            .iter()
            .find(|found| {
                let Some((href, Match::Exact)) = &found.definition else {
                    return false;
                };
                found.bus == bus
                    && found.address.eq_ignore_ascii_case(address)
                    && found.can_route == route
                    && match self.source {
                        UtilitySource::Plugin(wanted, _) => href == wanted,
                        UtilitySource::Macro(_) => true,
                    }
            })
            .cloned();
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
        if !emissions_read && !SAFE_SERVICES.contains(&request[0]) {
            let found = self.target.as_ref().ok_or(elm::Error::UnverifiedTarget)?;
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
            self.session.verify_change(found, request)?;
        }
        self.session.adapter.request(request)
    }

    fn command(&mut self, line: &str) -> Result<String, elm::Error> {
        let query = elm::status_query(line).ok_or(elm::Error::UnverifiedTarget)?;
        self.session.adapter.command(&query)
    }

    fn log_macro(&mut self, file: Option<std::fs::File>) {
        self.session.adapter.log_macro(file);
    }
}
