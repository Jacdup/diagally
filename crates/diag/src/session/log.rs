//! The screen log, `screens.txt`, in ddt4all's format: the ECUs opened, what a
//! screen reads when it opens and after a button press, and the values each of a
//! button's requests writes, or was blocked from writing outside Expert mode.
//! Times are UTC times of day, as in the session log.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::Path;
use std::time::SystemTime;

use super::RequestValues;
use crate::db::Screen;
use crate::elm::log::{open, time_of_day};

pub struct ScreenLog(Box<dyn Write + Send>);

impl ScreenLog {
    /// Appends to `screens.txt` in `dir`, as ddt4all does.
    pub fn in_dir(dir: &Path) -> io::Result<Self> {
        Ok(Self::new(open(dir, "screens.txt")?))
    }

    pub fn new(out: impl Write + Send + 'static) -> Self {
        Self(Box::new(out))
    }

    /// An ECU opened, by its definition's href.
    pub fn ecu(&mut self, href: &str) {
        self.write(&format!("ECU : {href}"));
    }

    /// What screen `name` read: for each request, the data the screen displays.
    pub fn reading(&mut self, name: &str, screen: &Screen, read: &BTreeMap<String, RequestValues>) {
        let mut requests: Vec<&str> = Vec::new();
        for display in &screen.displays {
            if !requests.contains(&display.request.as_str()) {
                requests.push(&display.request);
            }
        }
        for request in requests {
            // Requests sent only on demand aren't read.
            let Some(got) = read.get(request) else {
                continue;
            };
            let mut values: Vec<(&str, &str)> = Vec::new();
            for display in screen.displays.iter().filter(|d| d.request == request) {
                if values.iter().all(|(data, _)| *data != display.data) {
                    let value = got.values.get(&display.data).and_then(|v| v.as_deref());
                    values.push((&display.data, value.unwrap_or("NO DATA")));
                }
            }
            let time = now();
            self.write(&format!(
                "\t@ {time}\n\tScreen : {name}\tRequest : {request}\n\t\t{}",
                dict(&values)
            ));
        }
    }

    /// The values one of a button's requests sent, or was blocked from sending.
    pub(super) fn written(&mut self, values: &[(&str, &str)], blocked: bool) {
        let what = if blocked {
            "Blocked writing parameter"
        } else {
            "Writing parameter"
        };
        let time = now();
        self.write(&format!("\t@ {time}\n\t{what}: \n\t\t{}", dict(values)));
    }

    // A log that can't be written must not stop the diagnostics it records.
    fn write(&mut self, text: &str) {
        let _ = writeln!(self.0, "{text}").and_then(|()| self.0.flush());
    }
}

fn now() -> String {
    time_of_day(SystemTime::now())
}

/// A JSON object of `values`, spaced as ddt4all's Python writes one.
fn dict(values: &[(&str, &str)]) -> String {
    let quoted = |text: &str| serde_json::Value::from(text).to_string();
    let pairs: Vec<String> = values
        .iter()
        .map(|(name, value)| format!("{}: {}", quoted(name), quoted(value)))
        .collect();
    format!("{{{}}}", pairs.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Layout;
    use crate::elm::log::tests::Captured;

    /// The log, each time replaced by "T" once checked for its form.
    fn untimed(out: &Captured) -> String {
        out.text()
            .lines()
            .map(|line| match line.strip_prefix("\t@ ") {
                Some(time) => {
                    assert!(time.len() == 12 && time.as_bytes()[8] == b'.', "{time}");
                    "\t@ T\n".to_owned()
                }
                None => format!("{line}\n"),
            })
            .collect()
    }

    #[test]
    fn writes_ddt4all_format() {
        let out = Captured::default();
        let mut log = ScreenLog::new(out.clone());
        log.ecu("UCH_X84.json");
        let screen = Layout::from_json(
            br#"{"screens": {"Doors": {"displays": [
                {"text": "Speed", "request": "ReadSpeed"}, {"text": "Gear", "request": "ReadSpeed"},
                {"text": "Count", "request": "ReadCounter"}, {"text": "Odometer", "request": "ReadOdometer"},
                {"text": "Speed", "request": "ReadSpeed"}]}}}"#,
        )
        .unwrap()
        .screens
        .remove("Doors")
        .unwrap();
        let values = |pairs: &[(&str, Option<&str>)]| {
            pairs
                .iter()
                .map(|&(data, value)| (data.to_owned(), value.map(str::to_owned)))
                .collect()
        };
        let read = BTreeMap::from([
            (
                "ReadSpeed".to_owned(),
                RequestValues {
                    values: values(&[("Speed", Some("80")), ("Gear", None), ("Hidden", Some("1"))]),
                    problem: None,
                },
            ),
            (
                "ReadOdometer".to_owned(),
                RequestValues {
                    values: values(&[("Odometer", None)]),
                    problem: Some("refused".to_owned()),
                },
            ),
        ]);
        log.reading("Doors", &screen, &read);
        log.written(&[("Limit", "130"), ("Mode", "Sport \"S\"")], false);
        log.written(&[("Limit", "130")], true);

        assert_eq!(
            untimed(&out),
            "ECU : UCH_X84.json\n\
             \t@ T\n\tScreen : Doors\tRequest : ReadSpeed\n\t\t{\"Speed\": \"80\", \"Gear\": \"NO DATA\"}\n\
             \t@ T\n\tScreen : Doors\tRequest : ReadOdometer\n\t\t{\"Odometer\": \"NO DATA\"}\n\
             \t@ T\n\tWriting parameter: \n\t\t{\"Limit\": \"130\", \"Mode\": \"Sport \\\"S\\\"\"}\n\
             \t@ T\n\tBlocked writing parameter: \n\t\t{\"Limit\": \"130\"}\n"
        );
    }
}
