//! Screen layouts (`<ecu>.json.layout` in `ecu.zip`): screens grouped in categories,
//! each with labels, value fields and buttons at fixed positions in DDT2000 units
//! (ddt4all draws them at 1/8 scale).
//! Reads the format ddt4all's `dumpDOC` writes.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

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

    /// Some screen is listed: the app has something to show.
    pub fn has_screens(&self) -> bool {
        self.categories.values().any(|screens| !screens.is_empty())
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
    fn tolerates_missing_parts() {
        let layout = Layout::from_json(br#"{"screens": {"Empty": {}}}"#).unwrap();
        assert!(layout.categories.is_empty());
        assert!(!layout.has_screens());
        let empty = Layout::from_json(br#"{"categories": {"Main": []}}"#).unwrap();
        assert!(!empty.has_screens());
        assert!(layout.screens["Empty"].displays.is_empty());
    }
}
