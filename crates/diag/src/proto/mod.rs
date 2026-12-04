//! Diagnostic protocol layer, free of adapter I/O: ISO-TP framing and the
//! KWP2000/UDS reply conventions.

pub mod isotp;
mod negative;

pub use negative::NegativeResponse;
