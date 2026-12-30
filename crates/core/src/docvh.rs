//! `doc-vh`: a history of the published versions of a document.
//!
//! This is an example extension in the VH Log repository and may change, so
//! everything specific to it is in this file.

use serde::Serialize;
use serde_json::Value;

use crate::keys;
use crate::time;
use crate::vhlog::{self, Entry, Extension};

pub const PREFIX: &str = "doc-vh:";

pub struct DocVh;

impl Extension for DocVh {
    fn check_state(&self, state: &Value, earlier: &[&Value]) -> Result<(), String> {
        let text = |name: &str| {
            state
                .get(name)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
        };
        let version = text("version").ok_or("the version record has no 'version'")?;
        text("status").ok_or("the version record has no 'status'")?;
        for name in ["title", "notes"] {
            if state.get(name).is_some_and(|v| !v.is_string()) {
                return Err(format!("'{name}' is not a string"));
            }
        }
        if let Some(files) = state.get("files") {
            let files = files.as_array().ok_or("'files' is not an array")?;
            for file in files {
                let hash = file.get("hash").and_then(Value::as_str);
                if !hash.is_some_and(keys::is_sha256_multihash) {
                    return Err("a file 'hash' is not a SHA-256 multihash".into());
                }
                if file.get("mediaType").and_then(Value::as_str).is_none() {
                    return Err("a file has no 'mediaType'".into());
                }
                if let Some(urls) = file.get("urls")
                    && !urls
                        .as_array()
                        .is_some_and(|u| u.iter().all(Value::is_string))
                {
                    return Err("'urls' is not an array of strings".into());
                }
            }
        }
        // An update to a version keeps every file it had.
        if let Some(before) = earlier
            .iter()
            .rev()
            .find(|r| r.get("version").and_then(Value::as_str) == Some(version))
        {
            let now = file_hashes(state);
            if file_hashes(before).iter().any(|h| !now.contains(h)) {
                return Err("a file was removed from a published version".into());
            }
        }
        Ok(())
    }
}

pub fn file_hashes(record: &Value) -> Vec<&str> {
    record
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|f| f.get("hash").and_then(Value::as_str))
        .collect()
}

/// The `mediaType` recorded for a file hash.
pub fn media_type<'a>(record: &'a Value, hash: &str) -> Option<&'a str> {
    record
        .get("files")?
        .as_array()?
        .iter()
        .find(|f| f.get("hash").and_then(Value::as_str) == Some(hash))?
        .get("mediaType")?
        .as_str()
}

#[derive(Debug, Clone, Serialize)]
pub struct Version {
    pub version: String,
    pub status: String,
    pub published: String,
    pub updated: String,
}

/// The document register, built from the entries up to a chosen one.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Register {
    pub versions: Vec<Version>,
}

impl Register {
    pub fn build<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> Self {
        let mut register = Register::default();
        for entry in entries {
            let Some(record) = &entry.state else { continue };
            let field = |name: &str| record[name].as_str().unwrap_or_default().to_string();
            let at = time::format(entry.version_time);
            match register
                .versions
                .iter_mut()
                .find(|v| v.version == field("version"))
            {
                Some(existing) => {
                    existing.status = field("status");
                    existing.updated = at;
                }
                None => register.versions.push(Version {
                    version: field("version"),
                    status: field("status"),
                    published: at.clone(),
                    updated: at,
                }),
            }
        }
        register
    }

    /// The version most recently published.
    pub fn latest(&self) -> Option<&Version> {
        self.versions.last()
    }

    pub fn get(&self, version: &str) -> Option<&Version> {
        self.versions.iter().find(|v| v.version == version)
    }
}

/// Log identifiers written in a copy, in any file type that holds them as text.
pub fn identifiers_in(document: &[u8]) -> Vec<String> {
    let mut found = Vec::new();
    for (start, window) in document.windows(PREFIX.len()).enumerate() {
        if window != PREFIX.as_bytes() {
            continue;
        }
        let scid: String = document[start + PREFIX.len()..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric())
            .map(|b| *b as char)
            .collect();
        if scid.len() == 46 && !found.contains(&scid) {
            found.push(scid);
        }
    }
    found
}

/// Which of these histories to check a document against: the one it names, or
/// else one that records it, or else the first. Nothing is verified here.
pub fn choose<'a>(document: &[u8], histories: impl Iterator<Item = &'a [u8]>) -> Option<usize> {
    let named = identifiers_in(document);
    let hash = keys::multihash(document);
    let holds = |log: &[u8], text: &str| log.windows(text.len()).any(|w| w == text.as_bytes());
    let rank = |log: &[u8]| {
        let first: Option<Value> = vhlog::split_lines(log)
            .first()
            .and_then(|line| serde_json::from_slice(line).ok());
        let scid = first.and_then(|f| f["parameters"]["scid"].as_str().map(str::to_string));
        let is_named = scid.is_some_and(|scid| named.contains(&scid));
        (is_named, holds(log, &hash))
    };
    histories
        .enumerate()
        .max_by_key(|(index, log)| (rank(log), std::cmp::Reverse(*index)))
        .map(|(index, _)| index)
}
