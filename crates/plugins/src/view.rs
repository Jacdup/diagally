//! A plugin's window, as data the app renders.

use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize)]
pub struct View {
    /// What the plugin does to the ECU, shown first.
    pub warning: Option<&'static str>,
    /// How to prepare the car, if it needs it.
    pub hint: Option<&'static str>,
    pub fields: Vec<Field>,
    pub actions: Vec<Action>,
    pub status: Option<Status>,
    /// An action to repeat while the window is open, every so many milliseconds.
    pub poll: Option<(&'static str, u32)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Field {
    pub id: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub value: String,
    /// The most characters an input takes.
    pub max: Option<usize>,
    /// An action run when the value changes.
    pub on_change: Option<&'static str>,
    /// A button beside the field.
    pub action: Option<Action>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Read only.
    Text,
    Input,
    /// "true" or "false".
    Toggle,
}

#[derive(Debug, Clone, Serialize)]
pub struct Action {
    pub id: &'static str,
    pub label: &'static str,
    /// Writes to the ECU.
    pub danger: bool,
    pub enabled: bool,
    /// Asked before running it.
    pub confirm: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    pub text: String,
    pub level: Level,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Ok,
    Warning,
    Bad,
}

impl Field {
    pub fn text(id: &'static str, label: &'static str, value: impl Into<String>) -> Self {
        Self {
            id,
            label,
            kind: Kind::Text,
            value: value.into(),
            max: None,
            on_change: None,
            action: None,
        }
    }

    pub fn input(
        id: &'static str,
        label: &'static str,
        value: impl Into<String>,
        max: usize,
    ) -> Self {
        Self {
            kind: Kind::Input,
            max: Some(max),
            ..Self::text(id, label, value)
        }
    }
}

impl Action {
    pub fn new(id: &'static str, label: &'static str) -> Self {
        Self {
            id,
            label,
            danger: false,
            enabled: true,
            confirm: None,
        }
    }

    /// An action that writes to the ECU, asking `confirm` first.
    pub fn danger(id: &'static str, label: &'static str, confirm: &'static str) -> Self {
        Self {
            danger: true,
            confirm: Some(confirm),
            ..Self::new(id, label)
        }
    }

    pub fn enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }
}

impl Status {
    pub fn new(text: impl Into<String>, level: Level) -> Self {
        Self {
            text: text.into(),
            level,
        }
    }
}
