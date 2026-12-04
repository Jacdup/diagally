//! A Live screen's values recorded over time, in ddt4all's format
//! (`param_widget.py` `prepare_recording`, `export_record`): a "Time (ms)"
//! column and a "<data>(<unit>)" column per value the screen reads, then a row
//! per reading, separated by ';'. Unlike ddt4all, rows are written as they come,
//! so stopping the app loses none, a value with no reading is "N/A" in its own
//! column, and fields holding ';', a quote or a line break are quoted.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::iter;
use std::time::Instant;

use diag::db::{EcuFile, Screen};
use diag::session::RequestValues;

pub struct Recording<W: Write> {
    out: W,
    /// Name of the screen recorded.
    pub screen: String,
    /// The request and data of each value column.
    columns: Vec<(String, String)>,
    started: Instant,
    rows: usize,
}

impl<W: Write> Recording<W> {
    /// Starts recording `screen`, named `name`, of the ECU `file` describes,
    /// writing the header. Values the screen only reads on demand are left out,
    /// as ddt4all does.
    pub fn start(mut out: W, name: &str, screen: &Screen, file: &EcuFile) -> io::Result<Self> {
        let mut columns = Vec::new();
        for field in &screen.displays {
            let read = file.request(&field.request).is_some_and(|r| !r.manual_send);
            let column = (field.request.clone(), field.data.clone());
            if read && !columns.contains(&column) {
                columns.push(column);
            }
        }
        let names = columns.iter().map(|(_, data)| {
            let unit = file.data.get(data).map_or("", |d| d.unit.as_str());
            format!("{data}({unit})")
        });
        write_row(&mut out, iter::once("Time (ms)".to_owned()).chain(names))?;
        Ok(Self {
            out,
            screen: name.to_owned(),
            columns,
            started: Instant::now(),
            rows: 0,
        })
    }

    /// Adds a reading of the screen, as `read_screen` returns it.
    pub fn add(&mut self, values: &BTreeMap<String, RequestValues>) -> io::Result<()> {
        let time = format!("{:.3}", self.started.elapsed().as_secs_f64() * 1000.0);
        let cells = self.columns.iter().map(|(request, data)| {
            values
                .get(request)
                .and_then(|read| read.values.get(data).cloned().flatten())
                .unwrap_or_else(|| "N/A".into())
        });
        write_row(&mut self.out, iter::once(time).chain(cells))?;
        self.out.flush()?;
        self.rows += 1;
        Ok(())
    }

    /// Ends the recording; returns its number of readings.
    pub fn finish(mut self) -> io::Result<usize> {
        self.out.flush()?;
        Ok(self.rows)
    }
}

/// One line, fields separated by ';'; fields holding ';', a quote or a line
/// break are quoted.
fn write_row(out: &mut impl Write, fields: impl Iterator<Item = String>) -> io::Result<()> {
    let fields: Vec<String> = fields
        .map(|field| {
            if field.contains([';', '"', '\n', '\r']) {
                format!("\"{}\"", field.replace('"', "\"\""))
            } else {
                field
            }
        })
        .collect();
    writeln!(out, "{}", fields.join(";"))
}

#[cfg(test)]
mod tests {
    use diag::db::Layout;

    use super::*;

    const ECU: &str = r#"{
        "obd": {"protocol": "CAN", "send_id": "745", "recv_id": "765", "funcaddr": "26"},
        "data": {"Speed": {"unit": "km/h"}, "Mode": {}, "Button": {}},
        "devices": [],
        "requests": [
            {"name": "ReadSpeed", "sentbytes": "2101", "receivebyte_dataitems": {"Speed": {"firstbyte": 3}, "Mode": {"firstbyte": 4}}},
            {"name": "ReadButton", "sentbytes": "2102", "manualsend": true, "receivebyte_dataitems": {"Button": {"firstbyte": 3}}}
        ]
    }"#;

    const SCREEN: &str = r#"{"screens": {"Main": {"displays": [
        {"text": "Speed", "request": "ReadSpeed"},
        {"text": "Mode", "request": "ReadSpeed"},
        {"text": "Speed", "request": "ReadSpeed"},
        {"text": "Button", "request": "ReadButton"}
    ]}}}"#;

    fn reading(speed: Option<&str>, mode: Option<&str>) -> BTreeMap<String, RequestValues> {
        let values = [("Speed", speed), ("Mode", mode)]
            .into_iter()
            .map(|(data, value)| (data.to_owned(), value.map(str::to_owned)))
            .collect();
        BTreeMap::from([(
            "ReadSpeed".to_owned(),
            RequestValues {
                values,
                problem: None,
            },
        )])
    }

    #[test]
    fn records_like_ddt4all() {
        let file = EcuFile::from_json(ECU.as_bytes()).unwrap();
        let screen = Layout::from_json(SCREEN.as_bytes()).unwrap().screens["Main"].clone();
        let mut recording = Recording::start(Vec::new(), "Main", &screen, &file).unwrap();
        recording
            .add(&reading(Some("42"), Some("On; Eco")))
            .unwrap();
        recording.add(&reading(None, Some("Say \"hi\""))).unwrap();
        recording.add(&BTreeMap::new()).unwrap();
        let rows = recording.rows;
        let text = String::from_utf8(recording.out).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(rows, 3);
        // The value read only on demand has no column; the one shown twice, one.
        assert_eq!(lines[0], "Time (ms);Speed(km/h);Mode()");
        let fields = |line: &str| line.split_once(';').unwrap().1.to_owned();
        assert_eq!(fields(lines[1]), "42;\"On; Eco\"");
        assert_eq!(fields(lines[2]), "N/A;\"Say \"\"hi\"\"\"");
        assert_eq!(fields(lines[3]), "N/A;N/A");
        // Milliseconds since the start, to the microsecond.
        let (time, _) = lines[1].split_once(';').unwrap();
        let (_, fraction) = time.split_once('.').unwrap();
        assert!(
            time.parse::<f64>().unwrap() >= 0.0 && fraction.len() == 3,
            "{time}"
        );
    }
}
