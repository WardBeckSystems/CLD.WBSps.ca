// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The typed POST /api/cld body and its parse (XTM.WBSps.ca#22: one typed state schema for the faces and the crates).
//!
//! Why: the face (web/cld.ts `set`) sends this body. Its JSON Schema (`schema/cld-post.schema.json`, written by the
//! test `post_schema_is_current`) gives the face its TypeScript type (XTM tools/gen-types.mjs → web/api-types.ts), so
//! a key renamed here fails `npx tsc --noEmit` in the XTM.
//!
//! `parse` reads a body as `post` read it before (`enable` a JSON true / false, `src` a string), with the same error
//! texts. The test `typed_body_parses_back` sends a typed body through `parse`, so a key of the schema that `parse`
//! does not read fails it.

use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value};

/// The POST /api/cld body: ENABLE and / or the input. Why: the ENABLE key and the input pick of the face send it.
#[derive(Serialize, JsonSchema, Debug, PartialEq, Clone, Default)]
pub struct CldPost {
    /// ENABLE on or off. On: the line starts empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable: Option<bool>,
    /// The MXL flow of the input ("" for none).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
}

/// Reads a POST /api/cld body, whole, before anything changes.
///
/// Why: `post` applies only the typed body, so a bad key leaves the CLD as it was.
pub fn parse(d: &Map<String, Value>) -> Result<CldPost, String> {
    let enable = match d.get("enable") {
        None => None,
        Some(v) => Some(v.as_bool().ok_or("enable must be true or false")?),
    };
    let src = match d.get("src") {
        None => None,
        Some(v) => Some(v.as_str().ok_or("src must be a flow id")?.to_string()),
    };
    Ok(CldPost { enable, src })
}
