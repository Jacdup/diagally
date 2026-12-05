//! AB90 airbag reset (Clio III) (ddt4all `plugins/ab90_reset.py`).

use crate::reset::*;
use crate::{Info, Plugin};

pub const INFO: Info = Info {
    id: "ab90-airbag",
    name: "AB90 airbag reset",
    group: "Airbag",
    ecu: "AB90_J77_X85",
    make,
};

fn make() -> Box<dyn Plugin> {
    Box::new(Reset::new(
        AIRBAG,
        Step {
            session: session("Start Diagnostic Session"),
            request: "Synthèse état UCE",
            inputs: &[],
        },
        "crash détecté",
        &[("crash détecté", CRASH)],
        Some(NO_CRASH),
        Step {
            session: session("Start Diagnostic Session"),
            request: "Reset crash ou accès au mode fournisseur",
            inputs: &[("code d'accès pour reset UCE", "22041998")],
        },
    ))
}
