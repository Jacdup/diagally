//! Diagnostics core for diagally: adapter transport, ELM327 driver,
//! DoIP client, diagnostic protocols and the ECU database.

pub mod db;
pub mod doip;
pub mod elm;
pub mod hex;
pub mod identification;
pub mod macros;
pub mod obd;
pub mod proto;
pub mod session;
pub mod sim;
pub mod transport;
pub mod vin;
