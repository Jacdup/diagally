//! Laguna II UCH reset (ddt4all `plugins/laguna2_uch_reset.py`).

use crate::reset::*;
use crate::{Info, Plugin};

pub const INFO: Info = Info {
    id: "laguna2-uch",
    name: "Laguna II UCH reset",
    group: "UCH",
    ecu: "UCH___M2S_X74_et_X73",
    make,
};

fn make() -> Box<dyn Plugin> {
    Box::new(Reset::new(
        UCH,
        Step {
            session: ("Start Diagnostic Session", &[("Session Name", "APV")]),
            request: "Lecture Etats Antidémarrage et acces",
            inputs: &[],
        },
        "UCH vierge",
        &[("oui", VIRGIN), ("non", CODED)],
        None,
        Step {
            session: ("Start Diagnostic Session", &[("Session Name", "Etude")]),
            request: "Effacement_données_antidem_acces",
            inputs: &[],
        },
    ))
}
