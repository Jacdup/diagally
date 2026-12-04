//! Diagnostics core for diagally: adapter transport, ELM327 driver,
//! diagnostic protocols and the ECU database.

pub mod db;
pub mod elm;
pub mod hex;
pub mod macros;
pub mod proto;
pub mod session;
pub mod sim;
pub mod transport;
pub mod vin;
