//! Modus/Clio III EPS reset (ddt4all `plugins/clio3_eps_reset.py`), with the
//! EPS's VIN: read with the check, and written with its CRC. ddt4all's VIN write
//! fails since its move to Python 3.

use std::collections::BTreeMap;

use crate::reset::*;
use crate::view::{Action, Field, Level, Status, View};
use crate::{Ecu, Error, Info, Plugin, Use};

pub const INFO: Info = Info {
    id: "clio3-eps",
    name: "Modus/Clio III EPS reset",
    group: "EPS",
    ecu: "DAE_J77_X85_Gen2___v3.7",
    make,
};

const SESSION: (&str, &[(&str, &str)]) = session("Start Diagnostic Session");
const READ_VIN: &str = "RDBLI - VIN";
const WRITE_VIN: &str = "WDBLI - VIN";

struct Clio3Eps {
    reset: Reset,
    vin: String,
}

fn make() -> Box<dyn Plugin> {
    Box::new(Clio3Eps {
        reset: Reset::new(
            EPS,
            Step {
                session: SESSION,
                request: "RDBLI - System Frame",
                inputs: &[],
            },
            "Dongle status",
            &[("Système VIERGE - Aucun code mémorisé", VIRGIN)],
            Some(CODED),
            Step {
                session: session("SDS - Start Diagnostic $FB"),
                request: "WDBLI - Erase of Dongle_ID code",
                inputs: &[],
            },
        ),
        vin: String::new(),
    })
}

impl Plugin for Clio3Eps {
    fn view(&self) -> View {
        let write = Action::danger("write-vin", "Write VIN", "Write this VIN to the EPS?");
        View {
            fields: vec![
                Field::text("vin", "VIN", &self.vin),
                Field {
                    action: Some(write),
                    ..Field::input("new-vin", "New VIN", "", 17)
                },
            ],
            ..self.reset.view()
        }
    }

    fn act(
        &mut self,
        action: &str,
        fields: &BTreeMap<String, String>,
        ecu: &mut Ecu,
    ) -> Result<(), Error> {
        match action {
            "check" => {
                let read = ecu
                    .session(SESSION.0, SESSION.1)
                    .and_then(|()| ecu.send(READ_VIN, &[]));
                self.vin = read
                    .ok()
                    .and_then(|values| values.get("VIN").cloned().flatten())
                    .unwrap_or_default();
                self.reset.act("check", ecu)
            }
            "write-vin" => {
                let vin = fields
                    .get("new-vin")
                    .map(|v| v.trim().to_uppercase())
                    .unwrap_or_default();
                if vin.len() != 17 {
                    self.reset.status = Some(Status::new("A VIN has 17 characters", Level::Bad));
                    return Ok(());
                }
                let crc = diag::vin::crc(&vin);
                let written = ecu
                    .session(SESSION.0, SESSION.1)
                    .and_then(|()| ecu.send(WRITE_VIN, &[("VIN", &vin), ("CRC VIN", &crc)]));
                self.reset.status = Some(match written {
                    Ok(_) => {
                        self.vin = vin;
                        Status::new("VIN written", Level::Ok)
                    }
                    Err(e) => Status::new(e.to_string(), Level::Bad),
                });
                Ok(())
            }
            other => self.reset.act(other, ecu),
        }
    }

    fn uses(&self) -> Vec<Use> {
        let mut uses = self.reset.uses();
        uses.push((READ_VIN, vec!["VIN"]));
        uses.push((WRITE_VIN, vec!["VIN", "CRC VIN"]));
        uses
    }
}
