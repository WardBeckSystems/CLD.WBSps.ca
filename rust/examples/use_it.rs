// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! Checks a change for the CLD, as POST /api/cld does, and lists its four outputs.
use serde_json::json;
use wbs_cld::{body::parse, out_flow_id, status, TAPS_MIN};

fn main() {
    let body = json!({"src": "wbs-flow-master-1", "enable": true});
    let change = parse(body.as_object().unwrap()).expect("a good change");
    assert_eq!(change.enable, Some(true));
    // In the Tap, `wbs_cld::post` makes the change and `wbs_cld::plug` starts the delay.
    for (min, tap) in TAPS_MIN.iter().zip(status()["taps"].as_array().unwrap()) {
        assert_eq!(tap["flow"], out_flow_id(*min));
        println!("{} on {}: starts in {} s", tap["label"], tap["flow"], tap["starts_in_s"]);
    }
}
