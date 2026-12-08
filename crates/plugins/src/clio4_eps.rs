//! Clio IV EPS reset (ddt4all `plugins/clio4_eps_reset.py`).

use crate::reset::*;
use crate::{Info, Plugin};

pub const INFO: Info = Info {
    id: "clio4-eps",
    name: "Clio IV EPS reset",
    group: "EPS",
    ecu: "X98ph2_X87ph2_EPS_HFP_v1.00_20150622T140219_20160726T172209",
    make,
};

fn make() -> Box<dyn Plugin> {
    Box::new(Reset::new(
        EPS,
        Step {
            session: session("StartDiagnosticSession.extendedSession"),
            request: "DataRead.DongleState",
            inputs: &[],
        },
        "DongleState",
        &[
            ("NotOperational", NOT_OPERATIONAL),
            ("OperationalBlanked", VIRGIN),
            ("OperationalLearnt", CODED),
        ],
        None,
        Step {
            session: session("StartDiagnosticSession.supplierSession"),
            request: "SRBLID.DongleBlanking.Request",
            inputs: &[("Dongle.Code", "1976")],
        },
    ))
}
