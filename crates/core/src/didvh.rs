//! `did:vh`: a DID whose history is a VH Log and whose name gives no location.
//!
//! Follows the example extension in the VH Log repository. It may change, so
//! everything specific to it is in this file.

use serde_json::Value;

use crate::vhlog::{self, Extension};

pub const PREFIX: &str = "did:vh:";

/// The rules for the history of one `did:vh` DID.
pub struct DidVh {
    pub did: String,
}

impl Extension for DidVh {
    fn check_state(&self, state: &Value, _earlier: &[&Value]) -> Result<(), String> {
        if state["id"] == *self.did {
            Ok(())
        } else {
            Err(format!("the DID document's id is not {}", self.did))
        }
    }

    fn version_parameter(&self) -> (&'static str, &'static str) {
        ("method", PREFIX)
    }
}

/// The DID of a history whose first entry says it follows `did:vh`. Its SCID is
/// not checked yet.
pub fn did_of(log: &[u8]) -> Option<String> {
    let first: Value = serde_json::from_slice(vhlog::split_lines(log).first()?).ok()?;
    let parameters = &first["parameters"];
    parameters["method"].as_str()?.starts_with(PREFIX).then(|| {
        format!(
            "{PREFIX}{}",
            parameters["scid"].as_str().unwrap_or_default()
        )
    })
}
