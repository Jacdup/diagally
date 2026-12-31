//! ECU database: data definitions, requests, screens and the index, read from
//! ddt4all's `ecu.zip` (JSON) or DDT2000's data archive (XML).

mod addressing;
mod data;
mod database;
mod ecu_file;
mod faults;
mod layout;
pub mod xml;

pub use addressing::Addressing;
pub(crate) use data::python_float;
pub use data::{DataItem, EcuData, EncodeError, Endian};
pub use database::{AutoIdent, Database, DbError, Document, EcuEntry, Match, Project};
pub use ecu_file::{Device, EcuFile, Obd, Protocol, Request};
pub use faults::{Fault, FaultList};
pub use layout::{Button, Field, Font, Label, Layout, Rect, Screen, Send};
