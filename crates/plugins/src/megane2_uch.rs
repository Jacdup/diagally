//! Megane/Scenic II UCH reset (ddt4all `plugins/megane2_uch_reset.py`).

use crate::reset::*;
use crate::{Info, Plugin};

pub const INFO: Info = Info {
    id: "megane2-uch",
    name: "Megane/Scenic II UCH reset",
    group: "UCH",
    ecu: "UCH_84_J84_03_60",
    make,
};

fn make() -> Box<dyn Plugin> {
    Box::new(Reset::new(
        UCH,
        Step {
            session: session("Start Diagnostic Session"),
            request: "Status général des opérations badges Bits",
            inputs: &[],
        },
        "VSC UCH vierge (NbBadgeAppris=0)",
        &[("Vierge", VIRGIN), ("Codée", CODED)],
        None,
        Step {
            session: session("StartDiagSession Etude"),
            request: "RAZ EEPROM",
            inputs: &[],
        },
    ))
}
