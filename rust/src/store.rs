// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The saved state of the CLD: cld.json (the source and ENABLE) next to the log of the Tap.
//!
//! Why a separate file: the disk is one job. Used by: api.rs (`save` after each POST), lib.rs (`file` at the start).

use crate::st;
use serde_json::json;
use std::path::PathBuf;
use wbs_rackio::lock;

/// Gives the path of cld.json, next to the log.
pub(crate) fn file() -> PathBuf {
    wbs_log::log_path().with_file_name("cld.json")
}

/// Writes the source and ENABLE to cld.json. A failure goes to the log.
///
/// Why: the CLD must come back as it was after a restart of the Tap.
pub(crate) fn save() {
    let v = { let g = lock(st()); json!({"src": g.src, "enable": g.enable}) };
    if let Err(e) = std::fs::write(file(), serde_json::to_string_pretty(&v).unwrap_or_default()) {
        wbs_log::warn("cld", &format!("could not save {}: {e}", file().display()));
    }
}
