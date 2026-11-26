//! ECU database: data definitions, requests, screens and the `ecu.zip` index,
//! in the JSON format ddt4all produces.

mod data;

pub use data::{DataItem, EcuData, EncodeError, Endian};
