//! Megane/Scenic III UCH reset (ddt4all `plugins/megane3_uch_reset.py`).

use crate::reset::*;
use crate::{Info, Plugin};

pub const INFO: Info = Info {
    id: "megane3-uch",
    name: "Megane/Scenic III UCH reset",
    group: "UCH",
    ecu: "BCM_X95_SW_2_V_1_2",
    make,
};

fn make() -> Box<dyn Plugin> {
    Box::new(Reset::new(
        UCH,
        Step {
            session: session("Start Diagnostic Session"),
            request: "Read_A_AC_General_Identifiers_Learning_Status_(bits)_BCM_Input/Output",
            inputs: &[],
        },
        "VSC UCH vierge (NbBadgeAppris=0)",
        &[("Actif", VIRGIN), ("inactif", CODED)],
        None,
        Step {
            session: session("Start Diagnostic Session"),
            request: "SR_RESERVED VSC 1",
            inputs: &[],
        },
    ))
}
