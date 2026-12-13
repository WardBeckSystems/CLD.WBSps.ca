// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The tests of the typed GET /api/cld reply (types.rs) and POST body (body.rs), XTM.WBSps.ca#22.
//!
//! - `same_json_as_before`: the typed reply gives the same JSON as the `json!` reply before it, so the face does not
//!   change.
//! - `schema_is_current`, `post_schema_is_current`: schema/cld.schema.json and cld-post.schema.json are the schemas of
//!   the reply and the body now. A change to types.rs or body.rs fails them until the files are written again:
//!   `WBS_SCHEMA_BLESS=1 cargo test -p wbs-cld schema_is_current`, then commit the files and run
//!   `node tools/gen-types.mjs` in the XTM.
//! - `typed_body_parses_back`, `parse_errors_and_whole`: `parse` reads every key of the schema, with the same errors.

use super::*;
use crate::ring::{ring_frames, ring_path};
use serde_json::json;

/// Gives peaks in dBFS as api.rs does. Why: `json_before` must not lean on the code it checks.
fn db(v: &[f32]) -> Vec<f64> {
    v.iter().map(|p| if *p > 1e-6 { (20.0 * (*p as f64).log10() * 10.0).round() / 10.0 } else { -120.0 }).collect()
}

/// Gives the reply of state `g` as the `json!` code gave it before types.rs (kept here word for word).
///
/// Why: `same_json_as_before` compares the typed reply with it.
fn json_before(g: &Cld) -> Value {
    let rate = g.rate.max(1) as f64;
    let filled = g.written as f64 / rate;
    let taps: Vec<Value> = TAPS_MIN
        .iter()
        .enumerate()
        .map(|(k, &m)| {
            let d = m as f64 * 60.0;
            json!({"min": m, "flow": out_flow_id(m), "label": out_label(m), "live": g.enable && filled >= d,
                   "starts_in_s": if g.enable { (d - filled).max(0.0).round() } else { d }, "dbfs": db(&g.out_peak[k])})
        })
        .collect();
    let bytes = if g.channels > 0 { ring_frames(g.rate.max(1)) * g.channels as u64 * 2 } else { 0 };
    json!({
        "id": "CLD", "enable": g.enable, "src": g.src, "src_label": g.src_label, "channels": g.channels, "rate": g.rate,
        "filled_s": filled.min(TAPS_MIN[3] as f64 * 60.0).round(), "max_s": TAPS_MIN[3] * 60, "taps": taps,
        "in_dbfs": db(&g.in_peak), "ring": {"path": ring_path().display().to_string(), "bytes": bytes}, "error": g.error,
    })
}

/// Checks that the typed reply is the same JSON text (keys, order, numbers) as before, for a new CLD and a running one.
#[test]
fn same_json_as_before() {
    let mut g = Cld::default();
    let text = |g: &Cld| (serde_json::to_string(&api::reply(g)).unwrap(), serde_json::to_string(&json_before(g)).unwrap());
    let (now, before) = text(&g);
    assert_eq!(now, before);
    g.enable = true;
    g.src = "wbs-test".into();
    g.src_label = "TEST".into();
    g.channels = 2;
    g.rate = 48_000;
    g.written = 48_000 * 60 * 20; // 20 minutes: the 15 is live, the 30 starts in 10 minutes.
    g.in_peak = vec![0.5, 0.0];
    g.out_peak[0] = vec![0.25, 1.0];
    g.error = "an error".into();
    let (now, before) = text(&g);
    assert_eq!(now, before);
}

/// Checks that a schema file is `now`, or writes it under `WBS_SCHEMA_BLESS=1`. Why: both schema tests share it.
fn check_schema(file: &str, now: String, test: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("schema").join(file);
    if std::env::var("WBS_SCHEMA_BLESS").is_ok_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &now).unwrap();
        return;
    }
    let stored = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(stored == now, "{} is not current: WBS_SCHEMA_BLESS=1 cargo test -p wbs-cld {test}, then node tools/gen-types.mjs in the XTM", path.display());
}

/// Checks that schema/cld.schema.json is the JSON Schema of the reply now.
///
/// Why: the XTM makes the TypeScript types of the face from this file; a change here that is not committed would
/// leave the face on the old types.
#[test]
fn schema_is_current() {
    check_schema("cld.schema.json", serde_json::to_string_pretty(&schemars::schema_for!(types::Cld)).unwrap() + "\n", "schema_is_current");
}

/// Checks that schema/cld-post.schema.json is the JSON Schema of the POST body now.
///
/// Why: the XTM makes the TypeScript type of the face's `set` from this file.
#[test]
fn post_schema_is_current() {
    // A key not sent is no change, and null is not a value: an Option is its type alone, not [T, null].
    let gen = schemars::gen::SchemaSettings::draft07().with(|s| s.option_add_null_type = false).into_generator();
    check_schema("cld-post.schema.json", serde_json::to_string_pretty(&gen.into_root_schema_for::<body::CldPost>()).unwrap() + "\n", "post_schema_is_current");
}

/// Checks that a typed POST body, as JSON, parses back to itself: every key of the schema is read by `parse`.
///
/// Why: `post` applies only what `parse` gives; a key renamed in body.rs but not in `parse` would be dropped.
#[test]
fn typed_body_parses_back() {
    for b in [body::CldPost { enable: Some(true), src: Some("wbs-test".into()) }, body::CldPost::default()] {
        let v = serde_json::to_value(&b).unwrap();
        assert_eq!(body::parse(v.as_object().unwrap()).as_ref(), Ok(&b), "{v}");
    }
}

/// Checks the error texts of `parse`, and that a body with a bad key changes nothing.
#[test]
fn parse_errors_and_whole() {
    let p = |v: Value| body::parse(v.as_object().unwrap());
    assert_eq!(p(json!({"enable": 1})), Err("enable must be true or false".into()));
    assert_eq!(p(json!({"src": 5})), Err("src must be a flow id".into()));
    // Before, ENABLE came on and then the bad src failed: now the body fails whole.
    assert!(p(json!({"enable": true, "src": 5})).is_err());
    let mut g = Cld { written: 99, ..Default::default() };
    assert!(api::apply(&mut g, p(json!({"enable": true, "src": "wbs-x"})).unwrap()), "a new source starts the worker again");
    assert!(g.enable && g.written == 0 && g.src == "wbs-x");
    assert!(!api::apply(&mut g, p(json!({"src": "wbs-x"})).unwrap()), "the same source does not");
}
