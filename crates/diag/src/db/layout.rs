//! Screen layouts (`<ecu>.json.layout` in `ecu.zip`): screens grouped in categories,
//! each with labels, value fields and buttons at fixed positions in DDT2000 units
//! (ddt4all draws them at 1/8 scale).
//! Reads the format ddt4all's `dumpDOC` writes.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize};

use super::{EcuFile, Request};
use crate::hex;

/// The category of values on no screen of the database. "…" sorts it last.
const UNLISTED: &str = "…not on any screen";
/// The category of output controls: actuators switched by hand.
const CONTROLS: &str = "…direct controls";

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Layout {
    /// Category name -> names of its screens, in display order.
    pub categories: BTreeMap<String, Vec<String>>,
    pub screens: BTreeMap<String, Screen>,
}

impl Layout {
    pub fn from_json(json: &[u8]) -> serde_json::Result<Self> {
        serde_json::from_slice(json)
    }

    /// Adds a screen for each value of `file` that can be read or written but is
    /// on no screen. Only writes of one value that also reads back are offered:
    /// a write of several sends zeros for those left empty.
    ///
    /// Output controls (2F, 30) get a screen each too, with a button that hands the
    /// output back to the ECU: `file` gets that request where it has none.
    pub fn add_unlisted(&mut self, file: &mut EcuFile) {
        // Values shown, and requests sent by buttons.
        let (mut shown, mut sent) = (BTreeSet::new(), BTreeSet::new());
        for screen in self.screens.values() {
            shown.extend(screen.displays.iter().map(|field| field.data.clone()));
            let sends = screen.buttons.iter().flat_map(|button| &button.send);
            sent.extend(sends.map(|send| send.request.clone()));
        }
        let service = |request: &Request| hex::parse(&request.sent_bytes)?.first().copied();
        // The smallest read of each value: some reads return the whole configuration.
        let mut reads: BTreeMap<&str, &Request> = BTreeMap::new();
        for request in &file.requests {
            let plain = matches!(service(request), Some(0x21 | 0x22))
                && request.inputs.is_empty()
                && !request.manual_send;
            for name in request.outputs.keys().filter(|_| plain) {
                let read = reads.entry(name).or_insert(request);
                if request.outputs.len() < read.outputs.len() {
                    *read = request;
                }
            }
        }
        let field = |data: &str, request: &Request| Field {
            data: data.to_owned(),
            request: request.name.clone(),
            ..Field::default()
        };
        let mut added = BTreeMap::new();
        for write in &file.requests {
            let mut inputs = write.inputs.keys();
            if let (Some(data), None) = (inputs.next(), inputs.next())
                && matches!(service(write), Some(0x2E | 0x3B))
                && !sent.contains(&write.name)
                && let Some(read) = reads.get(data.as_str())
            {
                let screen = Screen {
                    displays: vec![field(data, read)],
                    inputs: vec![field(data, write)],
                    buttons: vec![Button {
                        text: "Write".into(),
                        messages: vec![format!("Write {data:?}? Note its current value first.")],
                        send: vec![Send {
                            request: write.name.clone(),
                            ..Send::default()
                        }],
                        ..Button::default()
                    }],
                    ..Screen::default()
                };
                added.insert(data.clone(), screen);
            }
        }
        let mut controls: BTreeMap<Vec<u8>, Vec<&Request>> = BTreeMap::new();
        for request in &file.requests {
            let bytes = hex::parse(&request.sent_bytes).unwrap_or_default();
            let id = match bytes.first() {
                Some(0x2F) => bytes.get(..3),
                Some(0x30) => bytes.get(..2),
                _ => None,
            };
            // Templates that take their identifier as an input (00) can't be handed back.
            if let Some(id) = id.filter(|id| id[1..].iter().any(|&byte| byte != 0)) {
                controls.entry(id.to_vec()).or_default().push(request);
            }
        }
        let (mut controlled, mut releases) = (Vec::new(), Vec::new());
        for (id, requests) in controls {
            let title = control_title(&requests[0].name);
            let button = |text: &str, messages, request: &str| Button {
                text: text.to_owned(),
                messages,
                send: vec![Send {
                    request: request.to_owned(),
                    ..Send::default()
                }],
                ..Button::default()
            };
            let mut screen = Screen::default();
            // Returning control: the identifier, then 00 (UDS and KWP2000).
            let release = hex::upper(&id) + "00";
            let releases_it =
                |r: &Request| r.inputs.is_empty() && r.sent_bytes.eq_ignore_ascii_case(&release);
            if !requests.iter().any(|r| releases_it(r)) {
                let name = format!("Return control {release}");
                screen
                    .buttons
                    .push(button("Return control", Vec::new(), &name));
                releases.push(Request {
                    name,
                    sent_bytes: release.clone(),
                    reply_bytes: String::new(),
                    manual_send: true,
                    shift_bytes_count: 0,
                    min_bytes: 0,
                    deny_sds: Vec::new(),
                    inputs: BTreeMap::new(),
                    outputs: BTreeMap::new(),
                });
            }
            for request in requests {
                let action = request.name.rsplit(&title).next().unwrap_or_default();
                let action = Some(action.trim_matches('.')).filter(|a| !a.is_empty());
                let warning = format!(
                    "Take control of {title}? It stays so until you return control or the ECU's session ends."
                );
                let messages = if releases_it(request) {
                    Vec::new()
                } else {
                    vec![warning]
                };
                screen
                    .buttons
                    .push(button(action.unwrap_or("START"), messages, &request.name));
                for data in request.inputs.keys() {
                    screen.inputs.push(field(data, request));
                    screen
                        .displays
                        .extend(reads.get(data.as_str()).map(|read| field(data, read)));
                }
            }
            controlled.push((format!("Control: {title}"), screen));
        }
        for (data, read) in reads {
            if !shown.contains(data) {
                added.entry(data.to_owned()).or_insert_with(|| Screen {
                    displays: vec![field(data, read)],
                    ..Screen::default()
                });
            }
        }
        file.requests.extend(releases);
        controlled.sort_by(|a, b| a.0.cmp(&b.0));
        for (category, screens) in [
            (UNLISTED, added.into_iter().collect()),
            (CONTROLS, controlled),
        ] {
            for (mut name, screen) in screens {
                while self.screens.contains_key(&name) {
                    name.push('…');
                }
                let names = self.categories.entry(category.into()).or_default();
                names.push(name.clone());
                self.screens.insert(name, screen);
            }
        }
    }

    /// Some screen is listed: the app has something to show.
    pub fn has_screens(&self) -> bool {
        self.categories.values().any(|screens| !screens.is_empty())
    }
}

/// What an output control drives: "Air conditioning state" for "IOControl.Air
/// conditioning state.START.V_ON".
fn control_title(name: &str) -> String {
    let action = [
        "iocontrol",
        "outputcontrol",
        "output control",
        "start",
        "stop",
        "v_on",
        "v_off",
    ];
    let kept: Vec<&str> = name
        .split('.')
        .filter(|part| !action.contains(&part.to_lowercase().as_str()))
        .collect();
    if kept.is_empty() {
        name.to_owned()
    } else {
        kept.join(".")
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Screen {
    pub width: i32,
    pub height: i32,
    /// CSS colour, e.g. "rgb(255,255,255)".
    pub color: String,
    /// Requests to send, in order, when the screen opens.
    pub presend: Vec<Send>,
    pub labels: Vec<Label>,
    /// Read-only values.
    pub displays: Vec<Field>,
    /// Editable values.
    pub inputs: Vec<Field>,
    pub buttons: Vec<Button>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Font {
    pub name: String,
    pub size: f64,
    #[serde(deserialize_with = "flag")]
    pub bold: bool,
    #[serde(deserialize_with = "flag")]
    pub italic: bool,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Label {
    pub text: String,
    pub color: String,
    #[serde(rename(deserialize = "fontcolor"))]
    pub font_color: String,
    pub alignment: String,
    #[serde(rename(deserialize = "bbox"))]
    pub rect: Rect,
    pub font: Font,
}

/// A data value shown (or edited) next to its name.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Field {
    /// Data name, also the output or input name in `request`.
    #[serde(rename(deserialize = "text"))]
    pub data: String,
    pub request: String,
    pub color: String,
    #[serde(rename(deserialize = "fontcolor"))]
    pub font_color: String,
    /// Width of the name part; the value takes the rest of `rect`.
    pub width: i32,
    pub rect: Rect,
    pub font: Font,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Button {
    pub text: String,
    pub rect: Rect,
    pub font: Font,
    /// Notices to show, one after another, before sending.
    pub messages: Vec<String>,
    pub send: Vec<Send>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Send {
    #[serde(rename(deserialize = "RequestName"))]
    pub request: String,
    /// Milliseconds to wait after sending, as text.
    #[serde(rename(deserialize = "Delay"))]
    pub delay: String,
}

/// Converted DDT2000 files say "1"/"0"; ddt4all's screen editor writes booleans.
fn flag<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Flag {
        Bool(bool),
        Text(String),
    }
    Ok(match Flag::deserialize(deserializer)? {
        Flag::Bool(on) => on,
        Flag::Text(text) => text == "1",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: &str = r#"{
        "screens": {
            "Speed": {
                "width": 9000, "height": 6000, "color": "rgb(255,255,255)",
                "presend": [{"Delay": "100", "RequestName": "StartSession"}],
                "labels": [{"text": "Vehicle", "color": "rgb(0,0,0)", "alignment": "2",
                    "fontcolor": "rgb(0,0,0)", "bbox": {"left": 10, "top": 20, "height": 300, "width": 4000},
                    "font": {"name": "Arial", "size": 8.25, "bold": "1", "italic": "0"}}],
                "displays": [{"text": "Speed", "request": "ReadSpeed", "color": "rgb(200,200,200)",
                    "width": 2000, "rect": {"left": 10, "top": 400, "height": 300, "width": 4000},
                    "font": {"name": "Arial", "size": 12, "bold": false, "italic": true},
                    "fontcolor": "rgb(0,0,0)"}],
                "buttons": [{"text": "Reset", "uniquename": "Reset_0",
                    "rect": {"left": 10, "top": 800, "height": 300, "width": 1000},
                    "font": {"name": "Arial", "size": 8, "bold": "0", "italic": "0"},
                    "messages": ["Engine off?"], "send": [{"Delay": "0", "RequestName": "Reset"}]}],
                "inputs": []
            }
        },
        "categories": {"Instruments": ["Speed"]}
    }"#;

    #[test]
    fn parses_ddt4all_layout() {
        let layout = Layout::from_json(LAYOUT.as_bytes()).unwrap();
        assert_eq!(layout.categories["Instruments"], ["Speed"]);
        assert!(layout.has_screens());
        let screen = &layout.screens["Speed"];
        assert_eq!((screen.width, screen.height), (9000, 6000));
        assert_eq!(screen.presend[0].request, "StartSession");
        assert_eq!(screen.presend[0].delay, "100");

        let label = &screen.labels[0];
        assert_eq!(label.rect.width, 4000);
        assert!(label.font.bold && !label.font.italic);

        let display = &screen.displays[0];
        assert_eq!(
            (display.data.as_str(), display.request.as_str()),
            ("Speed", "ReadSpeed")
        );
        assert_eq!(display.rect.top, 400);
        assert!(!display.font.bold && display.font.italic);

        let button = &screen.buttons[0];
        assert_eq!(button.messages, ["Engine off?"]);
        assert_eq!(button.send[0].request, "Reset");
    }

    #[test]
    fn adds_the_values_on_no_screen() {
        let mut file = EcuFile::from_json(
            br#"{"devices": [], "data": {}, "requests": [
                {"name": "ReadSpeed", "sentbytes": "2101", "receivebyte_dataitems": {"Speed": {}}},
                {"name": "ReadAll", "sentbytes": "221001", "receivebyte_dataitems": {"AC": {}, "Gear": {}}},
                {"name": "ReadAC", "sentbytes": "22216E", "receivebyte_dataitems": {"AC": {}}},
                {"name": "WriteAC", "sentbytes": "2E216E00", "sendbyte_dataitems": {"AC": {}}},
                {"name": "WriteAll", "sentbytes": "2E100100", "sendbyte_dataitems": {"AC": {}, "Gear": {}}},
                {"name": "WriteBlind", "sentbytes": "2E999900", "sendbyte_dataitems": {"Blind": {}}},
                {"name": "IOControl.AC state.STOP", "sentbytes": "2F201E00"},
                {"name": "IOControl.AC state.START.V_ON", "sentbytes": "2F201E0301"},
                {"name": "OutputControl.Start.Blower", "sentbytes": "2F422F031E", "sendbyte_dataitems": {"Gear": {}}}]}"#,
        )
        .unwrap();
        let mut layout = Layout::from_json(LAYOUT.as_bytes()).unwrap();
        layout.add_unlisted(&mut file);
        assert_eq!(layout.categories.keys().next_back().unwrap(), UNLISTED);
        // Speed is on a screen already, and Blind can't be read back.
        assert_eq!(layout.categories[UNLISTED], ["AC", "Gear"]);
        let ac = &layout.screens["AC"];
        assert_eq!(ac.displays[0].request, "ReadAC");
        assert_eq!(ac.buttons[0].send[0].request, "WriteAC");
        // Written only together with another value: shown, not offered.
        assert_eq!(layout.screens["Gear"].displays[0].request, "ReadAll");
        assert!(layout.screens["Gear"].buttons.is_empty());

        let controls = ["Control: AC state", "Control: Blower"];
        assert_eq!(layout.categories[CONTROLS], controls);
        let buttons = |screen: &str| -> Vec<(String, String, bool)> {
            let buttons = &layout.screens[screen].buttons;
            let sent = |b: &Button| file.request(&b.send[0].request).unwrap().sent_bytes.clone();
            buttons
                .iter()
                .map(|b| (b.text.clone(), sent(b), b.messages.is_empty()))
                .collect()
        };
        let button = |text: &str, sent: &str, unasked| (text.to_owned(), sent.to_owned(), unasked);
        assert_eq!(
            buttons(controls[0]),
            [
                button("STOP", "2F201E00", true),
                button("START.V_ON", "2F201E0301", false)
            ]
        );
        // The file has no way to stop the blower: the standard one is added.
        assert_eq!(
            buttons(controls[1]),
            [
                button("Return control", "2F422F00", true),
                button("START", "2F422F031E", false)
            ]
        );
        assert_eq!(layout.screens[controls[1]].inputs[0].data, "Gear");
    }

    #[test]
    fn tolerates_missing_parts() {
        let layout = Layout::from_json(br#"{"screens": {"Empty": {}}}"#).unwrap();
        assert!(layout.categories.is_empty());
        assert!(!layout.has_screens());
        let empty = Layout::from_json(br#"{"categories": {"Main": []}}"#).unwrap();
        assert!(!empty.has_screens());
        assert!(layout.screens["Empty"].displays.is_empty());
    }
}
