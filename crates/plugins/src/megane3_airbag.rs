//! Megane III airbag reset (ddt4all `plugins/megane3_ab_reset.py`).

use crate::reset::*;
use crate::{Info, Plugin};

pub const INFO: Info = Info {
    id: "megane3-airbag",
    name: "Megane III airbag reset",
    group: "Airbag",
    ecu: "MRSZ_X95_L38_L43_L47_20110505T101858",
    make,
};

fn make() -> Box<dyn Plugin> {
    let mut reset = Reset::new(
        AIRBAG,
        Step {
            session: (
                "Start Diagnostic Session",
                &[("Session Name", "extendedDiagnosticSession")],
            ),
            request: "Synthèse état UCE avant crash",
            inputs: &[],
        },
        "crash détecté",
        &[("crash détecté", CRASH)],
        None,
        Step {
            session: (
                "Start Diagnostic Session",
                &[("Session Name", "systemSupplierSpecific")],
            ),
            request: "Reset crash ou accès au mode fournisseur",
            inputs: &[("code d'accès pour reset UCE", "27081977")],
        },
    );
    reset.crash_check = Some(CrashCheck {
        current: "Synth\u{e8}se \u{e9}tat UCE",
        crash: "crash détecté",
        clear: "pas de crash détecté",
    });
    Box::new(reset)
}
