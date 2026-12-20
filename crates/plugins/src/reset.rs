//! The plugin most of ddt4all's are: read the ECU's state, then reset it.

use std::collections::BTreeMap;

use diag::elm;

use crate::view::{Action, Level, Status, View};
use crate::{Ecu, Error, Use};

/// A request sent in a session, each named as the ECU definition names them.
pub struct Step {
    /// The session request and its inputs.
    pub session: (&'static str, &'static [(&'static str, &'static str)]),
    pub request: &'static str,
    pub inputs: &'static [(&'static str, &'static str)],
}

/// How a value read reads to the user.
pub struct Outcome {
    pub text: &'static str,
    pub level: Level,
    /// The ECU holds data to reset.
    pub resettable: bool,
}

pub struct Reset {
    pub warning: &'static str,
    pub check: Step,
    pub crash_check: Option<CrashCheck>,
    /// The data the check reads, and what each of its values means.
    pub value: &'static str,
    pub outcomes: &'static [(&'static str, Outcome)],
    /// What any other value means; `None` makes it unexpected.
    pub otherwise: Option<Outcome>,
    pub reset: Step,
    pub reset_label: &'static str,
    pub confirm: &'static str,
    /// The reset needs no check first.
    pub always: bool,
    pub resettable: bool,
    pub status: Option<Status>,
}

impl Reset {
    pub fn view(&self) -> View {
        View {
            warning: Some(self.warning),
            actions: vec![
                Action::new("check", "Check"),
                Action::danger("reset", self.reset_label, self.confirm)
                    .enabled(self.always || self.resettable),
            ],
            status: self.status.clone(),
            ..View::default()
        }
    }

    pub fn act(&mut self, action: &str, ecu: &mut Ecu) -> Result<(), Error> {
        match action {
            "check" => {
                let read = |values: BTreeMap<String, Option<String>>| {
                    values
                        .get(self.value)
                        .cloned()
                        .flatten()
                        .filter(|v| !v.trim().is_empty())
                };
                let outcome = if let Some(check) = &self.crash_check {
                    let (name, inputs) = self.check.session;
                    ecu.session(name, inputs).and_then(|()| {
                        let mut reading = |request, inputs| {
                            let value = match ecu.send(request, inputs) {
                                Ok(values) => read(values),
                                Err(
                                    Error::Missing(_)
                                    | Error::Adapter(elm::Error::UnsupportedService),
                                ) => None,
                                Err(Error::Adapter(elm::Error::Adapter(message)))
                                    if message == "NO DATA" =>
                                {
                                    None
                                }
                                Err(Error::Refused(negative))
                                    if matches!(negative.code, 0x11 | 0x12 | 0x31) =>
                                {
                                    None
                                }
                                Err(error) => return Err(error),
                            };
                            Ok(check.decode(value.as_deref()))
                        };
                        let now = reading(check.current, &[])?;
                        let saved = reading(self.check.request, self.check.inputs)?;
                        Ok(crash_outcome(now, saved))
                    })
                } else {
                    run(ecu, &self.check).map(|values| {
                        let value = read(values)?;
                        self.outcomes
                            .iter()
                            .find(|(label, _)| *label == value)
                            .map(|(_, outcome)| outcome)
                            .or(self.otherwise.as_ref())
                    })
                };
                self.resettable = false;
                self.status = Some(match outcome {
                    Ok(Some(outcome)) => {
                        self.resettable = outcome.resettable;
                        Status::new(outcome.text, outcome.level)
                    }
                    Ok(None) => Status::new("Unexpected reply", Level::Bad),
                    Err(e) => Status::new(e.to_string(), Level::Bad),
                });
            }
            "reset" => {
                self.status = Some(match run(ecu, &self.reset) {
                    Ok(_) => Status::new("Done", Level::Ok),
                    Err(e) => Status::new(e.to_string(), Level::Bad),
                });
                self.resettable = false;
            }
            _ => {}
        }
        Ok(())
    }

    pub fn uses(&self) -> Vec<Use> {
        let names = |inputs: &[(&'static str, &'static str)]| {
            inputs.iter().map(|(name, _)| *name).collect()
        };
        let mut uses = vec![
            (self.check.session.0, names(self.check.session.1)),
            (self.check.request, vec![self.value]),
            (self.reset.session.0, names(self.reset.session.1)),
            (self.reset.request, names(self.reset.inputs)),
        ];
        if let Some(check) = &self.crash_check {
            uses.push((check.current, vec![self.value]));
        }
        uses
    }
}

/// A crash check that compares current and saved readings.
pub struct CrashCheck {
    pub current: &'static str,
    pub crash: &'static str,
    pub clear: &'static str,
}

#[derive(Clone, Copy)]
enum CrashState {
    Crash,
    Clear,
    Unknown,
}

impl CrashCheck {
    fn decode(&self, value: Option<&str>) -> CrashState {
        match value.map(str::trim) {
            Some(value) if value.eq_ignore_ascii_case(self.crash) => CrashState::Crash,
            Some(value) if value.eq_ignore_ascii_case(self.clear) => CrashState::Clear,
            _ => CrashState::Unknown,
        }
    }
}

fn crash_outcome(current: CrashState, saved: CrashState) -> Option<&'static Outcome> {
    match (current, saved) {
        (CrashState::Crash, _) | (_, CrashState::Crash) => Some(&CRASH),
        (CrashState::Clear, CrashState::Clear) => Some(&NO_CRASH),
        _ => None,
    }
}

#[test]
fn a_clear_airbag_status_requires_two_recognized_clear_readings() {
    let check = CrashCheck {
        current: "Read current status",
        crash: "crash",
        clear: "clear",
    };
    let outcome = |current, saved| crash_outcome(check.decode(current), check.decode(saved));
    for unknown in [None, Some(""), Some("unexpected enum value")] {
        assert!(outcome(unknown, Some("clear")).is_none());
        assert!(outcome(Some("clear"), unknown).is_none());
        assert_eq!(outcome(unknown, Some("crash")).unwrap().text, CRASH.text);
        assert_eq!(outcome(Some("crash"), unknown).unwrap().text, CRASH.text);
    }
    assert_eq!(
        outcome(Some("clear"), Some("clear")).unwrap().text,
        NO_CRASH.text
    );
}

/// Enters the step's session, then sends its request.
pub fn run(ecu: &mut Ecu, step: &Step) -> Result<BTreeMap<String, Option<String>>, Error> {
    let (session, inputs) = step.session;
    ecu.session(session, inputs)?;
    ecu.send(step.request, step.inputs)
}

impl crate::Plugin for Reset {
    fn view(&self) -> View {
        Reset::view(self)
    }

    fn act(
        &mut self,
        action: &str,
        _: &BTreeMap<String, String>,
        ecu: &mut Ecu,
    ) -> Result<(), Error> {
        Reset::act(self, action, ecu)
    }

    fn uses(&self) -> Vec<Use> {
        Reset::uses(self)
    }
}

/// A reset of these texts, to fill in with its ECU's requests.
pub struct Texts {
    pub warning: &'static str,
    pub reset_label: &'static str,
    pub confirm: &'static str,
    /// The reset needs no check first.
    pub always: bool,
}

pub const UCH: Texts = Texts {
    warning: "Erases the UCH's key data.",
    reset_label: "Reset UCH",
    confirm: "Erase the UCH's key data?",
    always: false,
};

pub const AIRBAG: Texts = Texts {
    warning: "Clears the airbag ECU's crash data.",
    reset_label: "Reset airbag ECU",
    confirm: "Clear the crash data?",
    always: true,
};

pub const EPS: Texts = Texts {
    warning: "Erases the EPS immobiliser data.",
    reset_label: "Reset EPS",
    confirm: "Erase the EPS immobiliser data?",
    always: false,
};

pub const VIRGIN: Outcome = Outcome {
    text: "Virgin",
    level: Level::Ok,
    resettable: false,
};
pub const CODED: Outcome = Outcome {
    text: "Coded",
    level: Level::Warning,
    resettable: true,
};
pub const NOT_OPERATIONAL: Outcome = Outcome {
    text: "Not operational",
    level: Level::Ok,
    resettable: false,
};
pub const CRASH: Outcome = Outcome {
    text: "Crash recorded",
    level: Level::Bad,
    resettable: true,
};
pub const NO_CRASH: Outcome = Outcome {
    text: "No crash recorded",
    level: Level::Ok,
    resettable: false,
};

/// A session request without inputs.
pub const fn session(
    request: &'static str,
) -> (&'static str, &'static [(&'static str, &'static str)]) {
    (request, &[])
}

impl Reset {
    /// A reset with `texts`, reading `value` with `check` to tell what it holds.
    pub fn new(
        texts: Texts,
        check: Step,
        value: &'static str,
        outcomes: &'static [(&'static str, Outcome)],
        otherwise: Option<Outcome>,
        reset: Step,
    ) -> Self {
        Self {
            warning: texts.warning,
            check,
            crash_check: None,
            value,
            outcomes,
            otherwise,
            reset,
            reset_label: texts.reset_label,
            confirm: texts.confirm,
            always: texts.always,
            resettable: false,
            status: None,
        }
    }
}
