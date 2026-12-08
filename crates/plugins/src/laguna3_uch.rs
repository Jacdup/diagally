//! Laguna III UCH reset (ddt4all `plugins/laguna3_uch_reset.py`).

use crate::reset::*;
use crate::{Info, Plugin};

pub const INFO: Info = Info {
    id: "laguna3-uch",
    name: "Laguna III UCH reset",
    group: "UCH",
    ecu: "BCM_X91_L43_S_S_SWC_v1.30_20140613T140906",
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
        "BCM_IS_BLANK_S",
        &[("true", VIRGIN), ("false", CODED)],
        None,
        Step {
            session: session("Start Diagnostic Session"),
            request: "SR_RESERVED VSC 1",
            inputs: &[],
        },
    ))
}
