//! `describe`: the manifest. It is `pack.toml`, compiled in, so the answer does not depend on
//! where PRISM's pack host runs the library from. Tests check that every file it names exists.

use serde_json::Value;

/// `pack.toml` as shipped.
pub const PACK_TOML: &str = include_str!("../pack.toml");

/// Keys PRISM's discovery reads for itself; they are not part of the manifest.
const TRANSPORT_KEYS: [&str; 3] = ["native", "sidecar", "timeout_secs"];

/// The manifest as JSON.
pub fn manifest() -> Result<Value, String> {
    let table: toml::Table = PACK_TOML
        .parse()
        .map_err(|e| format!("pack.toml is not valid TOML: {e}"))?;
    let mut value = serde_json::to_value(table).map_err(|e| e.to_string())?;
    if let Some(obj) = value.as_object_mut() {
        for k in TRANSPORT_KEYS {
            obj.remove(k);
        }
    }
    Ok(value)
}

pub fn describe() -> Vec<u8> {
    match manifest() {
        Ok(v) => prism_pack_sdk::reply(&v),
        Err(e) => prism_pack_sdk::error_reply(&e),
    }
}
