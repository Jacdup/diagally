//! Replays real ELM327 sessions recorded by ddt4all (`tests/fixtures/elm_traces.txt`,
//! cut from ddt4all logs by `tools/elm_traces.py`). Each case's recorded exchanges
//! must be used up in order, so diagally sends exactly what ddt4all sent, and its
//! results must be what ddt4all made of the same replies.

use std::cell::RefCell;
use std::panic::{self, AssertUnwindSafe};
use std::rc::Rc;

use super::*;
use crate::transport::ScriptedTransport;

const TRACES: &str = include_str!("../../tests/fixtures/elm_traces.txt");

struct Case {
    name: String,
    directives: Vec<String>,
    exchanges: Vec<(String, String)>,
}

fn cases() -> Vec<Case> {
    let lines: Vec<&str> = TRACES.lines().collect();
    let mut cases: Vec<Case> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if let Some(name) = line.strip_prefix("#> case ") {
            cases.push(Case {
                name: name.to_owned(),
                directives: Vec::new(),
                exchanges: Vec::new(),
            });
        } else if let Some(directive) = line.strip_prefix("#> ") {
            cases
                .last_mut()
                .expect("case first")
                .directives
                .push(directive.to_owned());
        } else if let Some((_, command)) = line.split_once("] Request: ") {
            // The reply starts after "Response: " and runs to the next entry.
            let (_, first) = lines[i]
                .split_once("] Response:")
                .expect("a response follows");
            let mut reply = vec![first.strip_prefix(' ').unwrap_or(first)];
            i += 1;
            while i < lines.len() && !lines[i].starts_with("> [") && !lines[i].starts_with('#') {
                reply.push(lines[i]);
                i += 1;
            }
            // ddt4all writes "TIMEOUT" where the prompt never came; the adapter didn't.
            let mut reply = reply.join("\r");
            if !reply.contains('>') {
                reply = reply.trim_end().trim_end_matches("TIMEOUT").to_owned();
            }
            let case = cases.last_mut().expect("case first");
            case.exchanges.push((format!("{command}\r"), reply));
        }
    }
    cases
}

fn error_kind(error: &Error) -> &'static str {
    match error {
        Error::Io(_) => "Io",
        Error::NotElm(_) => "NotElm",
        Error::Timeout(_) => "Timeout",
        Error::Adapter(_) => "Adapter",
        Error::Frames(_) => "Frames",
        Error::Invalid(_) => "Invalid",
        Error::NotConnected => "NotConnected",
    }
}

fn outcome<T>(result: Result<T, Error>, show: impl Fn(T) -> String) -> String {
    match result {
        Ok(value) => show(value),
        Err(error) => format!("error {}", error_kind(&error)),
    }
}

fn rate(text: &str) -> CanBitRate {
    match text {
        "500" => CanBitRate::Kbps500,
        "250" => CanBitRate::Kbps250,
        other => panic!("unknown bit rate {other}"),
    }
}

/// The recorded adapter, still reachable after a failed `Elm::init` drops its copy.
#[derive(Clone)]
struct Shared(Rc<RefCell<ScriptedTransport>>);

impl Transport for Shared {
    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.0.borrow_mut().write(data)
    }

    fn read_until(&mut self, delim: u8, timeout: Duration) -> io::Result<Vec<u8>> {
        self.0.borrow_mut().read_until(delim, timeout)
    }
}

fn run(case: &Case) {
    let adapter = Shared(Rc::new(RefCell::new(ScriptedTransport::new(
        &case.exchanges,
    ))));
    let mut elm: Option<Elm<Shared>> = None;
    for directive in &case.directives {
        let (action, expected) = match directive.split_once(" = ") {
            Some((action, expected)) => (action, Some(expected)),
            None => (directive.as_str(), None),
        };
        let words: Vec<&str> = action.split_whitespace().collect();
        if words == ["init"] {
            let got = match Elm::init(adapter.clone()) {
                Ok(started) => elm.insert(started).identity().to_owned(),
                Err(error) => format!("error {}", error_kind(&error)),
            };
            assert_eq!(Some(got.as_str()), expected, "init");
            continue;
        }
        let elm = elm.get_or_insert_with(|| Elm::new(adapter.clone()));
        match words.as_slice() {
            ["manual"] => elm.manual_flow_control = true,
            ["unmasked"] => elm.mask_fault_reads = false,
            ["connect", "can", tx, rx, bit_rate] => {
                elm.connect_can(tx, rx, rate(bit_rate)).expect("connects");
            }
            ["connected", "can", tx, rx, bit_rate, manual @ ..] => {
                elm.bus = Bus::Can {
                    request_id: tx.to_string(),
                    response_id: rx.to_string(),
                    rate: rate(bit_rate),
                };
                elm.manual_flow_control = manual == ["manual"];
            }
            ["connected", "kline"] => {
                elm.bus = Bus::KLine {
                    address: "7A".into(),
                    init: KLineInit::Fast,
                };
            }
            ["request", payload] => {
                let got = outcome(elm.request(&hex::parse(payload).unwrap()), |reply| {
                    hex::upper(&reply)
                });
                assert_eq!(Some(got.as_str()), expected, "request {payload}");
            }
            other => panic!("unknown directive {other:?}"),
        }
    }
    adapter.0.borrow().assert_finished();
}

#[test]
fn replays_ddt4all_sessions() {
    let cases = cases();
    assert!(cases.len() > 20, "fixture has its cases");
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let result = panic::catch_unwind(AssertUnwindSafe(|| run(case)));
            let message = result.err()?;
            let message = message
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| message.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            Some(format!("{}: {message}", case.name))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} of {} cases failed:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}
