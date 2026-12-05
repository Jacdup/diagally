//! ZOE, Fluence, Megane III and Scenic III EPS reset (ddt4all `plugins/megane3_eps_reset.py`).

use crate::reset::*;
use crate::{Info, Plugin};

pub const INFO: Info = Info {
    id: "megane3-eps",
    name: "ZOE/Fluence/Megane III EPS reset",
    group: "EPS",
    ecu: "DAE_X95_X38_X10_v1.88_20120228T113904",
    make,
};

fn make() -> Box<dyn Plugin> {
    Box::new(Reset::new(
        EPS,
        Step {
            session: session("SDS - Start Diagnostic Session $C0"),
            request: "DataRead.DID - Dongle state",
            inputs: &[],
        },
        "DID - Dongle state",
        &[
            ("Not operational", NOT_OPERATIONAL),
            ("Operational blank", VIRGIN),
            ("Operational learnt", CODED),
        ],
        None,
        Step {
            session: session("SDS - Start Diagnostic Session $FA"),
            request: "SRBLID - Dongle blanking",
            inputs: &[],
        },
    ))
}
