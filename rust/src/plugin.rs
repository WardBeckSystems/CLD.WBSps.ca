// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Plugs the CLD into the Tap: /api/cld, the device, the parameters and the signal path of its outputs.
//!
//! Why a separate file: the plugin contract of the Tap (`wbs_plugin`) is one job. Used by: lib.rs (`plug`).

use wbs_plugin::reply::loads_obj;
use wbs_plugin::{json_reply, Plugin, RouteResult};

/// The CLD plugin. Why: the Tap host routes /api/cld to it.
struct CldPlugin;

/// The routes and device of the CLD. Why: the Tap host calls these.
impl Plugin for CldPlugin {
    wbs_plugin::endpoints!();
    /// The plugin name.
    fn name(&self) -> &'static str {
        "cld"
    }

    /// The one CLD. Why: GET /api/plugins lists it.
    fn devices(&self) -> Vec<wbs_plugin::Device> {
        crate::devices()
    }

    /// Answers GET /api/cld.
    fn get(&self, path: &str, _query: &str) -> Option<RouteResult> {
        (path == "/api/cld").then(|| Ok(json_reply(&crate::status())))
    }

    /// Answers POST /api/cld.
    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        (path == "/api/cld").then(|| loads_obj(body).and_then(|d| crate::post(&d)).map(|v| json_reply(&v)))
    }
}

/// Plugs the CLD into the host, and starts it 3 s later.
///
/// Why: the Tap calls each plugin at the start. The CLD must wait until the MXL engine is up.
pub fn plug() {
    wbs_plugin::register(&CldPlugin);
    wbs_plugin::path::provide(hop);
    wbs_plugin::params::declare(params());
    // It transmits when the MXL engine is up.
    wbs_plugin::spawn_named("cld-start", || {
        std::thread::sleep(std::time::Duration::from_secs(3));
        crate::start();
    });
}

/// Gives the signal path of an output (wbs_plugin::path): the input, that many minutes late.
///
/// Why: the path view of the XTM explains where each flow comes from.
fn hop(flow: &str) -> Option<wbs_plugin::path::Hop> {
    use wbs_plugin::path::Hop;
    let min: u32 = flow.strip_prefix("wbs-cld-")?.parse().ok()?;
    let st = crate::status();
    let src = st["src"].as_str().unwrap_or("");
    let enable = st["enable"].as_bool().unwrap_or(false);
    let h = Hop::new().flow(src).step(format!("M423C: {min} minutes late{}", if enable { "" } else { " (ENABLE off: silence)" }));
    // No input, or ENABLE off: the delay carries silence by design (idle on the signal map, XTM #25).
    Some(if src.is_empty() || !enable { h.idle() } else { h })
}

/// Gives the parameters of the CLD for the registry: cld/….
///
/// Why: IS-07, IS-12, the API card and LOGIC read and set the CLD through these parameters.
pub fn params() -> Vec<wbs_plugin::params::Param> {
    use wbs_plugin::params::Param;
    const M: &str = "cld";
    const A: &str = "/api/cld";
    vec![
        Param::boolean(M, "cld/enable", "M423C · ENABLE").read(A, "/enable").write(A, r#"{"enable": $v}"#).on_air(),
        Param::text(M, "cld/src", "M423C · INPUT").read(A, "/src").write(A, r#"{"src": $v}"#).on_air(),
    ]
}
