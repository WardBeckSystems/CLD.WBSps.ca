// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The M423C (CLD), the Crazy Long Delay (the EFFECTS → CLD rack of the XTM).
//!
//! The user request (user, 2026-12-11): "a new module called a CLD … the Crazy long delay. This device takes in 1
//! signal and has 4 outputs 15 30 60 and 120 minutes delay outputs", "with an enable".
//!
//! One MXL receiver in, four MXL transmitters out (wbs-cld-15, -30, -60, -120). Each output is the input, that many
//! minutes late. As each routing point here, it is N channels: the outputs are as wide as the input
//! (1 … MAX_CHANNELS).
//!
//! ```text
//!   ENABLE   On: the input goes into the delay line, and the outputs play it back when it comes due. Off: nothing
//!            is written, the outputs are silence, and the line starts empty the next time it comes on.
//!   OUTPUTS  Each is silent until its delay has gone by after ENABLE (`starts_in_s`), then live (`live`).
//! ```
//!
//! Two hours of audio do not fit in memory (48 kHz stereo float: 2.8 GB). Thus the delay line is a ring on disk next
//! to the log (cld.ring), 16-bit, interleaved: 2 h + 1 s of frames (48 kHz stereo: 1.4 GB). It is made sparse when
//! ENABLE comes on, and it stays. Its contents are not kept after a restart of the TAP (the line starts empty).
//!
//! ```text
//! GET  /api/cld                    the CLD: input, enable, how full the line is, each output
//! POST /api/cld {enable?, src?}    src: an MXL flow id ("" nothing). Kept in cld.json beside the log.
//! ```
//!
//! Files: this file holds the state and the flow ids. ring.rs is the delay line on disk. line_clock.rs is its
//! clock. worker.rs is the audio thread. api.rs answers /api/cld. types.rs and body.rs are the typed reply and POST body (their JSON Schemas in
//! schema/ give the XTM face its types, XTM.WBSps.ca#22). store.rs keeps cld.json. plugin.rs plugs it all into the
//! Tap.

mod api;
#[cfg(test)]
mod api_tests;
pub mod body;
mod line_clock;
mod plugin;
mod ring;
mod store;
pub mod types;
mod worker;
pub use api::{devices, post, status};
pub use plugin::plug;

use serde_json::Value;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
use wbs_mxl::MxlFlow;
use wbs_rackio::lock;

/// The delays of the four outputs, minutes.
pub const TAPS_MIN: [u32; 4] = [15, 30, 60, 120];

/// Gives the flow id of the output with delay `min`: `wbs-cld-<min>`. Why: the worker, the API and the path must agree.
pub fn out_flow_id(min: u32) -> String {
    format!("wbs-cld-{min}")
}
/// Gives the label of the output with delay `min`: "M423C <min> MIN".
fn out_label(min: u32) -> String {
    format!("M423C {min} MIN")
}

/// The state of the CLD: the source, ENABLE, the format, the write head, the outputs, the peaks, the error and the
/// stop flag of the worker.
///
/// Why: the API and the worker share this one state under one lock.
#[derive(Default)]
struct Cld {
    src: String,
    src_label: String,
    enable: bool,
    channels: usize,
    rate: u32,
    /// The frames written after ENABLE (the write head of the line, before the wrap).
    written: u64,
    /// Where the line is on the media clock (line_clock.rs).
    clock: line_clock::LineClock,
    outs: Vec<Arc<MxlFlow>>,
    in_peak: Vec<f32>,
    out_peak: [Vec<f32>; 4],
    error: String,
    stop: Option<Arc<AtomicBool>>,
}

/// Gives the state of the CLD.
fn st() -> &'static Mutex<Cld> {
    static S: OnceLock<Mutex<Cld>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Cld::default()))
}

/// Brings back the CLD as it was saved, and starts it transmitting.
///
/// Why: its four outputs must always be there for the router and the receivers.
pub fn start() {
    if let Ok(text) = std::fs::read_to_string(store::file()) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            let mut g = lock(st());
            g.src = v.get("src").and_then(Value::as_str).unwrap_or_default().to_string();
            g.enable = v.get("enable").and_then(Value::as_bool).unwrap_or(false);
        }
    }
    worker::run();
}
