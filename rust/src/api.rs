// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The API of the CLD: GET and POST /api/cld, and the device (GET /api/plugins).
//!
//! Why a separate file: the API reads and changes the state, but does not play audio or touch the line. Used by:
//! lib.rs (re-exports `status`, `devices`, `post`), plugin.rs.

use crate::ring::{ring_frames, ring_path};
use crate::store::save;
use crate::worker::run;
use crate::body::{parse, CldPost};
use crate::{out_flow_id, out_label, st, types, Cld, TAPS_MIN};
use serde_json::{json, Map, Value};
use wbs_rackio::lock;

/// Gives peaks in dBFS, rounded to 0.1 dB, −120 for silence. Why: the face shows dBFS.
fn db(v: &[f32]) -> Vec<f64> {
    v.iter().map(|p| if *p > 1e-6 { (20.0 * (*p as f64).log10() * 10.0).round() / 10.0 } else { -120.0 }).collect()
}
/// Gives the state for GET /api/cld: the input, ENABLE, how full the line is, each output and the file of the line.
///
/// Why: the CLD face draws from this answer, and each POST answers with it.
pub fn status() -> Value {
    serde_json::to_value(reply(&lock(st()))).unwrap_or(Value::Null)
}

/// Gives the typed reply of state `g` (types.rs). Why: `status` sends it, and the tests compare it with the old JSON.
pub(crate) fn reply(g: &Cld) -> types::Cld {
    let rate = g.rate.max(1) as f64;
    let filled = g.written as f64 / rate;
    let taps = TAPS_MIN
        .iter()
        .enumerate()
        .map(|(k, &m)| {
            let d = m as f64 * 60.0;
            types::CldTap { min: m, flow: out_flow_id(m), label: out_label(m), live: g.enable && filled >= d,
                starts_in_s: if g.enable { (d - filled).max(0.0).round() } else { d }, dbfs: db(&g.out_peak[k]) }
        })
        .collect();
    let bytes = if g.channels > 0 { ring_frames(g.rate.max(1)) * g.channels as u64 * 2 } else { 0 };
    types::Cld {
        id: "CLD".into(), enable: g.enable, src: g.src.clone(), src_label: g.src_label.clone(), channels: g.channels, rate: g.rate,
        filled_s: filled.min(TAPS_MIN[3] as f64 * 60.0).round(), max_s: TAPS_MIN[3] * 60, taps,
        in_dbfs: db(&g.in_peak), ring: types::Ring { path: ring_path().display().to_string(), bytes }, error: g.error.clone(),
    }
}

/// Gives the CLD as a device (GET /api/plugins): one input, four outputs.
///
/// Why: the Tap lists each device of each plugin. The call is fast: it reads the state under its lock.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let g = lock(st());
    let filled = g.written as f64 / g.rate.max(1) as f64;
    vec![wbs_plugin::Device {
        id: "cld".into(),
        label: "M423C".into(),
        kind: "delay".into(),
        on: g.enable,
        writes: TAPS_MIN.iter().map(|m| out_flow_id(*m)).collect(),
        reads: (!g.src.is_empty()).then(|| g.src.clone()).into_iter().collect(),
        endpoints: vec!["/api/cld".into()],
        extra: json!({"channels": g.channels, "rate": g.rate, "filled_s": filled.min(TAPS_MIN[3] as f64 * 60.0).round(),
            "live": TAPS_MIN.iter().map(|m| g.enable && filled >= *m as f64 * 60.0).collect::<Vec<_>>()}),
    }]
}

/// Does one POST /api/cld (ENABLE, the source). Starts the worker again on a new source, saves cld.json and answers
/// with the state.
///
/// Why: the ENABLE key and the input pick of the face come here. `body::parse` reads the whole body first, so a bad
/// key changes nothing.
pub fn post(d: &Map<String, Value>) -> Result<Value, String> {
    let restart = apply(&mut lock(st()), parse(d)?);
    if restart || lock(st()).stop.is_none() {
        run();
    }
    save();
    Ok(status())
}

/// Applies a typed POST body to state `g`. Gives true when the source changed (the worker must start again).
///
/// Why: `post` and the tests share it.
pub(crate) fn apply(g: &mut Cld, b: CldPost) -> bool {
    if let Some(on) = b.enable {
        if on != g.enable {
            g.enable = on;
            g.written = 0; // On: the line starts empty. Off: nothing plays.
        }
    }
    match b.src {
        Some(s) if s != g.src => {
            g.src = s;
            g.src_label.clear();
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_the_one_cld() {
        let d = devices();
        assert_eq!(d.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["cld"]);
        assert_eq!(d[0].writes, ["wbs-cld-15", "wbs-cld-30", "wbs-cld-60", "wbs-cld-120"]);
    }
}
