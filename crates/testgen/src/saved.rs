//! Compares the saved cases with freshly made ones.
//!
//! `didwebvh-rs` signs with the time of day, so the proofs in a `did:webvh`
//! history differ on every run. Their `created` and `proofValue` are left out.
//! Running the cases checks those signatures. Everything else must be the same,
//! byte for byte.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use serde_json::Value;

use crate::Case;

/// The files that differ, are missing, or belong to no case.
pub fn differences(root: &Path, cases: &[Case]) -> io::Result<Vec<String>> {
    let mut made = BTreeMap::new();
    for case in cases {
        for (name, contents) in case.contents() {
            made.insert(format!("{}/{name}", case.name), contents);
        }
    }
    let mut saved = BTreeMap::new();
    for entry in fs::read_dir(root)? {
        let path = entry?.path();
        // Kept by hand: the VH Log draft's own example.
        if path.is_dir() && !path.ends_with("00-vh-log-draft-example") {
            read_all(root, &path, &mut saved)?;
        }
    }
    let mut names: Vec<&String> = made.keys().chain(saved.keys()).collect();
    names.sort();
    names.dedup();
    let same = |name: &String| match (made.get(name), saved.get(name)) {
        (Some(a), Some(b)) => a == b || (name.ends_with(".jsonl") && alike(a, b)),
        _ => false,
    };
    Ok(names.into_iter().filter(|n| !same(n)).cloned().collect())
}

fn read_all(root: &Path, folder: &Path, into: &mut BTreeMap<String, String>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            read_all(root, &path, into)?;
        } else {
            let name = path.strip_prefix(root).expect("under the root");
            let name = name.to_string_lossy().replace('\\', "/");
            into.insert(name, fs::read_to_string(&path)?);
        }
    }
    Ok(())
}

/// Whether two `did:webvh` histories differ only in when they were signed.
fn alike(a: &str, b: &str) -> bool {
    let entries = |text: &str| -> Option<Vec<Value>> {
        text.lines()
            .map(|line| {
                let mut entry: Value = serde_json::from_str(line).ok()?;
                for proof in entry["proof"].as_array_mut()? {
                    let proof = proof.as_object_mut()?;
                    proof.remove("created")?;
                    proof.remove("proofValue")?;
                }
                Some(entry)
            })
            .collect()
    };
    let is_did_webvh = |entries: &[Value]| {
        let method = entries.first().map(|e| &e["parameters"]["method"]);
        method.is_some_and(|m| m.as_str().is_some_and(|m| m.starts_with("did:webvh:")))
    };
    match (entries(a), entries(b)) {
        (Some(a), Some(b)) => is_did_webvh(&a) && a == b,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::alike;

    #[test]
    fn only_the_signing_time_of_a_did_webvh_history_may_differ() {
        let entry = |method: &str, state: &str, value: &str| {
            format!(
                r#"{{"parameters":{{"method":"{method}"}},"state":"{state}","proof":[{{"created":"{value}","proofValue":"{value}"}}]}}"#
            )
        };
        let first = entry("did:webvh:1.0", "a", "1");
        assert!(alike(&first, &entry("did:webvh:1.0", "a", "2")));
        assert!(!alike(&first, &entry("did:webvh:1.0", "b", "2")));
        let vh = entry("did:vh:1.0", "a", "1");
        assert!(!alike(&vh, &entry("did:vh:1.0", "a", "2")));
    }
}
