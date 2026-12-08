//! RSAT4 airbag reset (Twingo III, ZOE, Dokker, Duster II, Trafic III, Captur, Lodgy) (ddt4all `plugins/rsat4_reset.py`).

use crate::reset::*;
use crate::{Info, Plugin};

pub const INFO: Info = Info {
    id: "rsat4-airbag",
    name: "RSAT4 airbag reset",
    group: "Airbag",
    ecu: "RSAT4_ACU_eng_v15_20150511T131328",
    make,
};

fn make() -> Box<dyn Plugin> {
    Box::new(Reset::new(
        AIRBAG,
        Step {
            session: (
                "Start Diagnostic Session",
                &[("Session Name", "extendedDiagnosticSession")],
            ),
            request: "Reading of ECU state synthesis",
            inputs: &[],
        },
        "crash detected",
        &[("crash detected", CRASH), ("no crash detected", NO_CRASH)],
        None,
        Step {
            session: (
                "Start Diagnostic Session",
                &[("Session Name", "extendedDiagnosticSession")],
            ),
            request: "Reset Crash",
            inputs: &[("CLEDEV For reset crash", "13041976")],
        },
    ))
}
