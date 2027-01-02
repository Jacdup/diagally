//! One capability manager per physical adapter lifetime. Session's exclusive
//! borrow covers discovery and the operation together, including on retries.
use super::{Adapter, Error, Found, Session, allowed};
use crate::{
    db::{Match, Protocol},
    elm,
    identification::{self, VehicleInformation},
    obd,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicU64 = AtomicU64::new(1);
pub(super) struct Preview {
    token: String,
    checked: Instant,
    targets: Vec<&'static str>,
}

pub(super) struct Connection {
    generation: u64,
    pub(super) scanned: Vec<Found>,
    pub(super) live_scan: bool,
    pub(super) silent_routes: BTreeSet<(String, String)>,
    pub(super) reads: Vec<super::verification::ReadUnit>,
    link: Option<obd::Link>,
    pub(super) pending: Option<Preview>,
    sample: Option<Instant>,
}
impl Default for Connection {
    fn default() -> Self {
        Self {
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
            scanned: vec![],
            live_scan: false,
            silent_routes: BTreeSet::new(),
            reads: vec![],
            link: None,
            pending: None,
            sample: None,
        }
    }
}

impl<A: Adapter> Session<A> {
    pub fn generation(&self) -> u64 {
        self.connection.generation
    }
    pub fn discovered(&self) -> &[Found] {
        &self.connection.scanned
    }

    /// Discovery indices grouped by physical route. The first member is the
    /// general report's representative. A system can need a different member.
    pub fn coverage_groups(&self) -> Vec<Vec<usize>> {
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut routes = BTreeMap::new();
        for (index, found) in self.discovered().iter().enumerate() {
            let mut group = groups.len();
            if self.adapter.physical_can()
                && let (Protocol::Can, Some(route)) = (found.bus, &found.can_route)
                && !route.tx.is_empty()
                && !route.rx.is_empty()
            {
                group = *routes.entry(route.key()).or_insert(group);
            }
            if group == groups.len() {
                groups.push(vec![index]);
            } else {
                groups[group].push(index);
            }
        }
        for group in &mut groups {
            group.sort_by_key(|&i| match self.discovered()[i].definition {
                Some((_, Match::Exact)) => 0,
                Some((_, Match::Chosen)) => 1,
                Some((_, Match::Tested { answered, reads })) if answered == reads => 2,
                Some(_) => 3,
                None => 4,
            });
        }
        groups.sort_by_key(|group| group[0]);
        groups
    }

    /// The editor and saved inventory keep every address and definition.
    pub fn coverage_aliases(&self) -> BTreeSet<usize> {
        self.coverage_groups()
            .into_iter()
            .flat_map(|group| group.into_iter().skip(1))
            .collect()
    }

    pub fn coverage(&self) -> impl Iterator<Item = &Found> {
        self.coverage_groups()
            .into_iter()
            .map(|group| &self.discovered()[group[0]])
    }

    /// Saved cars and operator-selected definitions update the same inventory
    /// that diagnostics and the ECU editor consult.
    pub fn discovered_mut(&mut self) -> &mut Vec<Found> {
        self.connection.pending = None;
        &mut self.connection.scanned
    }

    fn with_obd<T>(
        &mut self,
        job: impl FnOnce(&mut A, &mut obd::Link) -> Result<T, elm::Error>,
    ) -> Result<T, Error> {
        self.adapter.obd_rate()?;
        self.forget_target();
        let link = &mut self.connection.link;
        if link.is_none() {
            *link = Some(obd::connect(&mut self.adapter, None)?);
        }
        Ok(job(
            &mut self.adapter,
            link.as_mut().expect("just discovered"),
        )?)
    }

    pub fn obd_pids(&mut self) -> Result<Vec<u8>, Error> {
        self.connection.sample = None;
        self.with_obd(|adapter, link| link.dashboard_ids(adapter, None))
    }

    pub fn dashboard_manufacturers(&self) -> &'static [obd::Manufacturer] {
        self.connection
            .link
            .as_ref()
            .map_or(&[], obd::Link::dashboard_manufacturers)
    }

    pub fn select_dashboard_manufacturer(
        &mut self,
        generation: u64,
        manufacturer: obd::Manufacturer,
    ) -> Result<Vec<u8>, Error> {
        if self.generation() != generation
            || !self.dashboard_manufacturers().contains(&manufacturer)
        {
            return Err(elm::Error::UnsupportedService.into());
        }
        self.connection.sample = None;
        self.with_obd(|adapter, link| link.dashboard_ids(adapter, Some(manufacturer)))
    }

    pub fn obd_signals(&mut self, ids: &[u8]) -> Result<Vec<obd::Pid>, Error> {
        self.with_obd(|a, l| l.signals(a, ids))
    }

    pub fn obd_read(
        &mut self,
        pids: &[u16],
    ) -> Result<(BTreeMap<u16, f64>, Option<Duration>), Error> {
        let previous = self.connection.sample.take();
        let values = self.with_obd(|a, l| obd::read(a, l, pids))?;
        let now = Instant::now();
        self.connection.sample = Some(now);
        Ok((
            values,
            previous
                .map(|t| now - t)
                .filter(|d| *d < Duration::from_secs(5)),
        ))
    }
    pub fn inspection_counters(&mut self) -> Result<obd::InspectionCounters, Error> {
        self.with_obd(obd::inspection_counters)
    }

    pub fn readiness(&mut self) -> Result<Vec<obd::Readiness>, Error> {
        self.with_obd(|a, l| obd::readiness(a, l))
    }

    /// Read standard identifiers directly, using only addresses from discovery
    /// or the scan. No ECU definition or diagnostic session change is needed.
    pub fn vehicle_information(&mut self, deadline: Instant) -> Result<VehicleInformation, Error> {
        self.vehicle_information_with_progress(deadline, |_| {})
    }

    /// Publish complete VIN replies before optional reads can hold up the report.
    /// Each snapshot includes prior responders so disagreements remain visible.
    pub fn vehicle_information_with_progress(
        &mut self,
        deadline: Instant,
        mut progress: impl FnMut(&VehicleInformation),
    ) -> Result<VehicleInformation, Error> {
        self.forget_target();
        // Use the link already discovered by the fault or readiness read.
        // Optional identification must never start a new emissions scan.
        let (mut information, responders) = if let Some(link) = &self.connection.link {
            obd::vehicle_information(&mut self.adapter, link, deadline, &mut progress)?
        } else {
            Default::default()
        };
        let gateway = self
            .adapter
            .doip_gateway()
            .map(|address| format!("{address:04X}"));
        if let Some(address) = &gateway
            && Instant::now() < deadline
        {
            self.adapter.connect_doip(address)?;
            information.gateway_vin = identification::uds_vin(&mut self.adapter, deadline)?;
            if information.gateway_vin.is_some() {
                progress(&information);
            }
        }
        let aliases = self.coverage_aliases();
        for (index, found) in self.connection.scanned.iter().enumerate() {
            if aliases.contains(&index) {
                continue;
            }
            if Instant::now() >= deadline {
                break;
            }
            let reached = match (found.bus, &found.can_route) {
                (Protocol::Can, Some(route))
                    if !responders.iter().any(|ecu| {
                        route.tx.eq_ignore_ascii_case(ecu.request_id)
                            && route.rx.eq_ignore_ascii_case(ecu.response_id)
                    }) =>
                {
                    self.adapter
                        .connect_can(&found.address, &route.tx, &route.rx, None)
                }
                (Protocol::Doip, _) => self.adapter.connect_doip(&found.address),
                _ => continue,
            };
            match reached {
                Ok(()) => {}
                Err(error) if error.requires_reconnect() => return Err(error.into()),
                Err(_) => continue,
            }
            let is_gateway = found.bus == Protocol::Doip
                && gateway
                    .as_ref()
                    .is_some_and(|address| address.eq_ignore_ascii_case(&found.address));
            let vin = if is_gateway {
                None
            } else {
                identification::uds_vin(&mut self.adapter, deadline)?
            };
            let row = identification::UdsInformation {
                ecu: found.address.clone(),
                bus: found.bus,
                vin,
                ..Default::default()
            };
            if row.vin.is_some() {
                information.update_uds(&row);
                progress(&information);
            }
            identification::uds(&mut self.adapter, row, deadline, |row| {
                information.update_uds(row);
                progress(&information);
            })?;
        }
        Ok(information)
    }

    pub fn obd_faults(&mut self) -> Result<obd::Faults, Error> {
        self.connection.pending = None;
        let initial = if self.connection.link.is_none() {
            self.adapter.obd_rate()?;
            self.forget_target();
            let (link, report) = obd::discover(&mut self.adapter, None, true)?;
            self.connection.link = Some(link);
            report
        } else {
            None
        };
        let mut report = match initial {
            Some(report) => report,
            None => self.with_obd(obd::faults)?,
        };
        // Only a successful stored or pending fault read contributes a target.
        if report.targets.is_empty() {
            return Ok(report);
        }
        report.confirmation = format!(
            "{}-{}",
            self.generation(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        self.connection.pending = Some(Preview {
            token: report.confirmation.clone(),
            checked: Instant::now(),
            targets: report.targets.clone(),
        });
        Ok(report)
    }
    /// Consume the exact preview once. Never rediscover or retry during a clear.
    pub fn clear_obd(
        &mut self,
        confirmation: &str,
    ) -> Result<(Vec<obd::ClearResult>, bool), Error> {
        allowed(&[obd::CLEAR], self.expert)?;
        let preview = self
            .connection
            .pending
            .take()
            .filter(|p| p.token == confirmation && p.checked.elapsed() < Duration::from_secs(300))
            .ok_or(elm::Error::UnverifiedTarget)?;
        self.forget_target();
        let link = self
            .connection
            .link
            .as_ref()
            .ok_or(elm::Error::NotConnected)?;
        let (results, lost) = obd::clear(&mut self.adapter, link, &preview.targets);
        if lost {
            self.connection = Connection::default();
        }
        Ok((results, lost))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Database, sim::Simulator};

    #[test]
    fn an_expired_preview_cannot_clear_even_if_the_vehicle_still_matches() {
        let mut s = Session::new(Simulator::new(Database::empty()));
        s.expert = true;
        let preview = s.obd_faults().unwrap();
        s.connection.pending.as_mut().unwrap().checked -= Duration::from_secs(300);
        assert!(s.clear_obd(&preview.confirmation).is_err());
        assert!(!s.obd_faults().unwrap().codes.is_empty());
    }

    #[test]
    fn a_new_adapter_cannot_inherit_old_targets_or_samples() {
        let mut s = Session::new(Simulator::new(Database::empty()));
        let old = s.obd_faults().unwrap();
        assert!(matches!(
            s.clear_obd(&old.confirmation),
            Err(Error::Blocked(obd::CLEAR))
        ));
        s.expert = true;
        let generation = s.generation();
        s.obd_read(&[13]).unwrap();
        s.replace_adapter(Simulator::new(Database::empty()))
            .unwrap();
        assert_ne!(s.generation(), generation);
        assert!(s.connection.link.is_none() && s.connection.sample.is_none());
        assert!(s.clear_obd(&old.confirmation).is_err());
        let fresh = s.obd_faults().unwrap();
        assert!(!fresh.codes.is_empty());
        assert!(s.clear_obd(&fresh.confirmation).is_ok());
        assert!(s.clear_obd(&fresh.confirmation).is_err());
    }
}
