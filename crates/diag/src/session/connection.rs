//! One capability manager per physical adapter lifetime. Session's exclusive
//! borrow covers discovery and the operation together, including on retries.
use super::{Adapter, Error, Found, Session, allowed};
use crate::{elm, obd};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicU64 = AtomicU64::new(1);
pub(super) struct Connection {
    generation: u64,
    pub(super) scanned: Vec<Found>,
    link: Option<obd::Link>,
    pending: Option<(String, Vec<&'static str>)>,
    sample: Option<Instant>,
}
impl Default for Connection {
    fn default() -> Self {
        Self {
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
            scanned: vec![],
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

    /// Saved cars and operator-selected definitions update the same inventory
    /// that diagnostics and the ECU editor consult.
    pub fn discovered_mut(&mut self) -> &mut Vec<Found> {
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

    pub fn obd_read(
        &mut self,
        pids: &[u8],
    ) -> Result<(BTreeMap<u8, f64>, Option<Duration>), Error> {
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
    pub fn readiness(&mut self) -> Result<Vec<obd::Readiness>, Error> {
        self.with_obd(|a, l| obd::readiness(a, l))
    }

    pub fn vehicle_vin(&mut self) -> Result<Option<String>, Error> {
        self.with_obd(|adapter, link| obd::vehicle_vin(adapter, link))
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
        report.confirmation = format!(
            "{}-{}",
            self.generation(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        self.connection.pending = Some((report.confirmation.clone(), report.targets.clone()));
        Ok(report)
    }
    /// Consume the exact preview once. Never rediscover or retry during a clear.
    pub fn clear_obd(
        &mut self,
        confirmation: &str,
    ) -> Result<(Vec<obd::ClearResult>, bool), Error> {
        allowed(&[obd::CLEAR], self.expert)?;
        let (_, targets) = self
            .connection
            .pending
            .take()
            .filter(|(token, targets)| token == confirmation && !targets.is_empty())
            .ok_or_else(|| Error::Missing("Read and confirm codes again before clearing".into()))?;
        self.forget_target();
        let link = self
            .connection
            .link
            .as_ref()
            .ok_or(elm::Error::NotConnected)?;
        let (results, lost) = obd::clear(&mut self.adapter, link, &targets);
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
