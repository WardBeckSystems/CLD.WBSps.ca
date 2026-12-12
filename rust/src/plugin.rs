// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The CLD plugs in /api/cld, its parameters and the signal path of its outputs.

use wbs_plugin::reply::loads_obj;
use wbs_plugin::{json_reply, Plugin, RouteResult};

struct CldPlugin;

impl Plugin for CldPlugin {
    wbs_plugin::endpoints!();
    fn name(&self) -> &'static str {
        "cld"
    }

    fn devices(&self) -> Vec<wbs_plugin::Device> {
        crate::devices()
    }

    fn get(&self, path: &str, _query: &str) -> Option<RouteResult> {
        (path == "/api/cld").then(|| Ok(json_reply(&crate::status())))
    }

    fn post(&self, path: &str, body: &str) -> Option<RouteResult> {
        (path == "/api/cld").then(|| loads_obj(body).and_then(|d| crate::post(&d)).map(|v| json_reply(&v)))
    }
}

/// Plug the CLD into the host.
pub fn plug() {
    wbs_plugin::register(&CldPlugin);
    wbs_plugin::path::provide(hop);
    wbs_plugin::params::declare(params());
    // it transmits once the MXL engine is up
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_secs(3));
        crate::start();
    });
}

/// The signal path of an output (wbs_plugin::path): the input, that many minutes late.
fn hop(flow: &str) -> Option<wbs_plugin::path::Hop> {
    use wbs_plugin::path::Hop;
    let min: u32 = flow.strip_prefix("wbs-cld-")?.parse().ok()?;
    let st = crate::status();
    Some(Hop::new().flow(st["src"].as_str().unwrap_or("")).step(format!(
        "CLD: {min} minutes late{}",
        if st["enable"].as_bool().unwrap_or(false) { "" } else { " (ENABLE off: silence)" }
    )))
}

/// The CLD's parameters for the registry (IS-07, IS-12, the API card, LOGIC): cld/….
pub fn params() -> Vec<wbs_plugin::params::Param> {
    use wbs_plugin::params::Param;
    const M: &str = "cld";
    const A: &str = "/api/cld";
    vec![
        Param::boolean(M, "cld/enable", "CLD · ENABLE").read(A, "/enable").write(A, r#"{"enable": $v}"#).on_air(),
        Param::text(M, "cld/src", "CLD · INPUT").read(A, "/src").write(A, r#"{"src": $v}"#).on_air(),
    ]
}
