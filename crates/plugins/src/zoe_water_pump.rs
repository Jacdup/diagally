//! ZOE water pump counters (ddt4all `plugins/zoe_waterpump_counter_reset.py`):
//! reads the EVC's four water pump counters and resets three of them to 0.
//! ddt4all's reset of the pump timer writes 0x40000000, not 0, and what 0 is for
//! its signed 32-bit data is unclear, so it is only read.

use std::collections::BTreeMap;

use crate::reset::session;
use crate::view::{Action, Field, Level, Status, View};
use crate::{Ecu, Error, Info, Plugin, Use};

pub const INFO: Info = Info {
    id: "zoe-water-pump",
    name: "ZOE water pump counters",
    group: "EV",
    ecu: "EVC_3180_RH5_510_V1.1_20210422T184714",
    make,
};

const READ_SESSION: (&str, &[(&str, &str)]) = session("StartDiagnosticSession.Default");
const WRITE_SESSION: (&str, &[(&str, &str)]) =
    session("StartDiagnosticSession.ExtendedDiagnosticSession");

struct Counter {
    /// The field's id.
    id: &'static str,
    label: &'static str,
    data: &'static str,
    read: &'static str,
    /// Its reset action's id and the request that writes it, if it can be reset.
    write: Option<(&'static str, &'static str)>,
}

const COUNTERS: [Counter; 4] = [
    Counter {
        id: "low",
        label: "Low speed",
        data: "($3349) Time Counter for the driving WEP in Low Speed",
        read: "DataRead.($3349) Time Counter for the driving WEP in Low Speed",
        write: Some((
            "reset-low",
            "DataWrite.($3349) Time Counter for the driving WEP in Low Speed",
        )),
    },
    Counter {
        id: "middle",
        label: "Middle speed",
        data: "($334A) Time Counter for the driving WEP in Middle Speed",
        read: "DataRead.($334A) Time Counter for the driving WEP in Middle Speed",
        write: Some((
            "reset-middle",
            "DataWrite.($334A) Time Counter for the driving WEP in Middle Speed",
        )),
    },
    Counter {
        id: "high",
        label: "High speed",
        data: "($334B) Time Counter for the driving WEP in High Speed",
        read: "DataRead.($334B) Time Counter for the driving WEP in High Speed",
        write: Some((
            "reset-high",
            "DataWrite.($334B) Time Counter for the driving WEP in High Speed",
        )),
    },
    Counter {
        id: "timer",
        label: "Pump timer",
        data: "($3531) V_Timer_DrivWEP_ON",
        read: "DataRead.($3531) V_Timer_DrivWEP_ON",
        write: None,
    },
];

#[derive(Default)]
struct WaterPump {
    values: [String; 4],
    status: Option<Status>,
}

fn make() -> Box<dyn Plugin> {
    Box::<WaterPump>::default()
}

impl WaterPump {
    fn read(&mut self, at: usize, ecu: &mut Ecu) -> Result<(), Error> {
        let counter = &COUNTERS[at];
        let values = ecu.send(counter.read, &[])?;
        self.values[at] = values
            .get(counter.data)
            .cloned()
            .flatten()
            .unwrap_or_default();
        Ok(())
    }

    /// Writes 0 to the counters at `ats`, then reads them back.
    fn reset(&mut self, ats: &[usize], ecu: &mut Ecu) -> Result<(), Error> {
        ecu.session(WRITE_SESSION.0, WRITE_SESSION.1)?;
        for &at in ats {
            let counter = &COUNTERS[at];
            let (_, write) = counter.write.expect("resettable");
            ecu.send(write, &[(counter.data, "0")])?;
            // Shown as read back where the ECU allows it.
            let _ = self.read(at, ecu);
        }
        Ok(())
    }
}

impl Plugin for WaterPump {
    fn view(&self) -> View {
        let fields = COUNTERS
            .iter()
            .zip(&self.values)
            .map(|(counter, value)| Field {
                action: counter
                    .write
                    .map(|(reset, _)| Action::danger(reset, "Reset", "Reset this counter to 0?")),
                ..Field::text(counter.id, counter.label, value)
            })
            .collect();
        View {
            warning: Some("Resets the water pump counters."),
            hint: Some(
                "Card in, gear in D, hold START until \"Remove card\", then P. Keep the card in.",
            ),
            fields,
            actions: vec![
                Action::new("read", "Read"),
                Action::danger("reset-all", "Reset all", "Reset these counters to 0?"),
            ],
            status: self.status.clone(),
            poll: None,
        }
    }

    fn act(
        &mut self,
        action: &str,
        _: &BTreeMap<String, String>,
        ecu: &mut Ecu,
    ) -> Result<(), Error> {
        let done = match action {
            "read" => ecu
                .session(READ_SESSION.0, READ_SESSION.1)
                .and_then(|()| (0..COUNTERS.len()).try_for_each(|at| self.read(at, ecu))),
            "reset-all" => {
                let resettable: Vec<_> = (0..COUNTERS.len())
                    .filter(|&at| COUNTERS[at].write.is_some())
                    .collect();
                self.reset(&resettable, ecu)
            }
            _ => match COUNTERS
                .iter()
                .position(|counter| counter.write.is_some_and(|(reset, _)| reset == action))
            {
                Some(at) => self.reset(&[at], ecu),
                None => return Ok(()),
            },
        };
        self.status = Some(match done {
            Ok(()) => Status::new("Done", Level::Ok),
            Err(e) => Status::new(e.to_string(), Level::Bad),
        });
        Ok(())
    }

    fn uses(&self) -> Vec<Use> {
        let mut uses = vec![(READ_SESSION.0, vec![]), (WRITE_SESSION.0, vec![])];
        for counter in &COUNTERS {
            uses.push((counter.read, vec![counter.data]));
            if let Some((_, write)) = counter.write {
                uses.push((write, vec![counter.data]));
            }
        }
        uses
    }
}
