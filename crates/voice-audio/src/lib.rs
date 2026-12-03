//! Microphone capture: the `Recorder` port on top of `cpal`.
//!
//! The sound maths ([`dsp`], [`capture`]) and the recording lifecycle ([`recorder`]) are
//! hardware-free and fully tested; only [`hardware`] talks to the real audio devices.

mod capture;
mod dsp;
mod hardware;
mod recorder;

pub use recorder::{CpalRecorder, DeviceHandle};
