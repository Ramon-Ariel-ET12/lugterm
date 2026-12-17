//! Diagnostics: environment checks, health reporting, and inspection helpers.

pub mod doctor;

pub use doctor::{Check, CheckStatus, DoctorReport};
