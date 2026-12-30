//! The optional second level: a DID names one signed list, and the list names
//! each document by its permanent identifier.
//!
//! A document then counts only if the list names it. Its signing keys need not
//! be in the DID, so neither the DID nor the list changes when they do. A DID
//! that names no list is checked by the rules for its keys instead.
//!
//! The names and the rules are made up here. See "A signed list of documents" in
//! `OPEN-QUESTIONS.md`.
//!
//! The list is a VH Log of its own kind, [`ListVh`]. The `state` of an entry is
//!
//! ```json
//! { "publisherDid": "did:…?versionId=1-Qm…",
//!   "records": [ { "log": "doc-vh:Qm…", "includes": "3-Qm…" } ] }
//! ```
//!
//! Records add up from entry to entry. `includes` is optional. It records a good
//! entry of that document's history, a checkpoint, so that a copy with another
//! entry in its place is refused. `"withdrawn": true` takes a document off the
//! list for good.

use serde_json::Value;

use crate::did_history::Listing;
use crate::docvh;
use crate::keys;
use crate::policy::{Publisher, publisher_in};
use crate::time::{self, Time};
use crate::vhlog::{self, Extension, Log};

pub const PREFIX: &str = "list-vh:";

/// A saved copy of a list, with its approvals if it has any.
pub type ListFile<'a> = (&'a [u8], Option<&'a [u8]>);

/// The rules for the history of a list.
pub struct ListVh;

impl Extension for ListVh {
    fn check_state(&self, state: &Value, earlier: &[&Value]) -> Result<(), String> {
        let named = publisher_in(state).ok_or("the list entry has no 'publisherDid'")?;
        if let Some(first) = earlier.first().and_then(|s| publisher_in(s))
            && first.did != named.did
        {
            return Err("the list entry names another publisher".into());
        }
        read_records(&state["records"])
            .map(|_| ())
            .ok_or_else(|| "the 'records' of the list entry cannot be read".into())
    }
}

/// An entry of a document's history that the list records as good.
#[derive(Debug, Clone)]
struct Checkpoint {
    number: u64,
    version_id: String,
}

/// One item in `records`.
struct Record<'a> {
    scid: &'a str,
    includes: Option<Checkpoint>,
    withdrawn: bool,
}

/// What the list says about one document.
#[derive(Default)]
pub struct Registration {
    /// Set when the list does not settle it: the reason.
    unknown: Option<String>,
    checkpoints: Vec<Checkpoint>,
    pub withdrawn: bool,
    /// When this copy of the list stops speaking, and why.
    ends: Option<(Time, String)>,
}

/// The list that a DID names, read from the copies given.
pub struct DocumentList {
    log: Log,
}

impl DocumentList {
    /// Finds the list named `name` among the copies. Other files are ignored.
    /// Copies that agree count as one, and the longest is used.
    /// `did_has` says whether the DID has the version with that `versionId`.
    pub fn find(
        name: &str,
        did: &str,
        did_has: impl Fn(&str) -> bool,
        files: &[ListFile<'_>],
        now: Time,
    ) -> Result<Self, String> {
        let mut chosen: Option<Log> = None;
        for (bytes, approvals) in files {
            let Ok(log) = vhlog::verify(bytes, *approvals, &ListVh, now) else {
                continue;
            };
            if name.strip_prefix(PREFIX) != Some(log.scid.as_str()) {
                continue;
            }
            let Some(best) = &chosen else {
                chosen = Some(log);
                continue;
            };
            if best
                .entries
                .iter()
                .zip(&log.entries)
                .any(|(a, b)| a.version_id != b.version_id)
            {
                return Err(
                    "two copies of the DID's list verify but disagree, so neither can be relied on"
                        .into(),
                );
            }
            if log.entries.len() > best.entries.len()
                || (log.entries.len() == best.entries.len() && log.failure.is_some())
            {
                chosen = Some(log);
            }
        }
        let log = chosen
            .ok_or("the DID names a list of its documents, and no usable copy of it was given")?;
        if log.entries.iter().any(|e| !e.needs_witnesses()) {
            return Err("the DID's list does not need an endorser for every entry".into());
        }
        let signs = |id: &String| {
            let mut signers = log.entries.iter().flat_map(|e| &e.signers);
            signers.any(|key| keys::multihash(key.multikey.as_bytes()) == *id)
        };
        if log
            .entries
            .iter()
            .any(|e| e.witness_ids().iter().any(signs))
        {
            return Err("an endorser of the DID's list also signs it".into());
        }
        let list = DocumentList { log };
        let named = list.publisher();
        if named.did != did {
            return Err(format!("the list does not name {did} as its publisher"));
        }
        let Some(cited) = named.version_id else {
            return Err(
                "the first entry of the DID's list does not cite a version of the DID".into(),
            );
        };
        if !did_has(&cited) {
            return Err(format!(
                "the DID history given does not have the version that the list cites, {cited}"
            ));
        }
        Ok(list)
    }

    /// The DID the list names, and the version of it that the first entry cites.
    fn publisher(&self) -> Publisher {
        publisher_in(&self.log.entries[0].active_state).expect("checked by ListVh")
    }

    /// The `versionId` and time of the newest entry this copy has.
    pub fn newest(&self) -> (&str, Time) {
        let last = self.log.entries.last().expect("has a first entry");
        (&last.version_id, last.version_time)
    }

    /// Why part of the list does not count, if so.
    pub fn problem(&self) -> Option<String> {
        let failure = self.log.failure.as_ref()?;
        Some(format!("the DID's list is broken from {failure}"))
    }

    /// When the list was closed, or promised an entry that this copy lacks.
    /// Nothing dated from then on can rely on it.
    fn ends(&self) -> Option<(Time, String)> {
        let last = self.log.entries.last().expect("has a first entry");
        if last.parameters["deactivated"] == true {
            let when = last.version_time;
            return Some((
                when,
                format!("the list was closed on {}", time::format(when)),
            ));
        }
        let until = self.log.heartbeat_deadline?;
        Some((
            until,
            format!(
                "the list promised a new entry by {}, and the copy given has none",
                time::format(until)
            ),
        ))
    }

    /// Whether the list was closed, or has missed an entry it promised.
    pub fn ended(&self) -> bool {
        self.log.deactivated
    }

    /// What the list says about the document history with this SCID.
    pub fn registration(&self, scid: &str) -> Registration {
        if let Some(problem) = self.problem() {
            return Registration::unknown(problem);
        }
        let mut named = false;
        let mut found = Registration {
            ends: self.ends(),
            ..Registration::default()
        };
        let states = self.log.entries.iter().filter_map(|e| e.state.as_ref());
        for record in states.flat_map(|s| read_records(&s["records"]).expect("checked by ListVh")) {
            // Withdrawal is for good, so later records for it are ignored.
            if record.scid == scid && !found.withdrawn {
                named = true;
                found.checkpoints.extend(record.includes);
                found.withdrawn = record.withdrawn;
            }
        }
        if !named {
            found.unknown =
                Some("the copy of the DID's list given does not name this document".into());
        }
        found
    }
}

/// `None` when any of it cannot be read. Nothing is ever skipped.
fn read_records(records: &Value) -> Option<Vec<Record<'_>>> {
    records
        .as_array()?
        .iter()
        .map(|record| {
            let includes = match record.get("includes") {
                None => None,
                Some(id) => {
                    let id = id.as_str()?;
                    Some(Checkpoint {
                        number: id.split_once('-')?.0.parse().ok()?,
                        version_id: id.to_string(),
                    })
                }
            };
            Some(Record {
                scid: record["log"].as_str()?.strip_prefix(docvh::PREFIX)?,
                includes,
                withdrawn: match record.get("withdrawn") {
                    None => false,
                    Some(value) => value.as_bool()?,
                },
            })
        })
        .collect()
}

impl Registration {
    pub fn unknown(why: String) -> Self {
        Registration {
            unknown: Some(why),
            ..Registration::default()
        }
    }

    /// Whether a checkpoint at entry `number` or later is in this copy of the
    /// document's history. Each entry fixes those before it, so then no
    /// document key alone could have made entry `number`.
    pub fn records(&self, history: &Log, number: u64) -> bool {
        self.unknown.is_none()
            && self.checkpoints.iter().any(|c| {
                c.number >= number && history.entries.iter().any(|e| e.version_id == c.version_id)
            })
    }

    /// Whether the list stands behind entry `number`, dated `at`, of this copy
    /// of the document's history.
    pub fn lookup(&self, history: &Log, number: u64, at: Time) -> Listing {
        if let Some(why) = &self.unknown {
            return Listing::CannotTell(why.clone());
        }
        if self.records(history, number) {
            return Listing::Listed;
        }
        let missing = |c: &&Checkpoint| {
            let mut entries = history.entries.iter();
            !entries.any(|e| e.version_id == c.version_id)
        };
        // A checkpoint this copy contradicts, at this entry or before it.
        let mut checkpoints = self.checkpoints.iter();
        if let Some(c) = checkpoints.find(|c| c.number <= number && missing(c)) {
            return Listing::NotListed(format!(
                "the DID's list records a different entry {} for this document",
                c.number
            ));
        }
        if let Some(c) = self.checkpoints.iter().find(missing) {
            return Listing::CannotTell(format!(
                "this copy of the history does not have entry {} as the DID's list records it",
                c.number
            ));
        }
        if self.withdrawn {
            return Listing::CannotTell(
                "the document was taken off the DID's list, which does not record this version"
                    .into(),
            );
        }
        match &self.ends {
            Some((ends, why)) if at >= *ends => Listing::CannotTell(why.clone()),
            _ => Listing::Listed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_entry_that_cannot_be_read_is_refused() {
        let check = |records: Value| {
            let state = json!({ "publisherDid": "did:vh:Qm", "records": records });
            ListVh.check_state(&state, &[]).is_ok()
        };
        for good in [
            json!([]),
            json!([{ "log": "doc-vh:Qm" }]),
            json!([{ "log": "doc-vh:Qm", "includes": "3-Qm" }]),
            json!([{ "log": "doc-vh:Qm", "withdrawn": true }]),
        ] {
            assert!(check(good.clone()), "{good}");
        }
        for bad in [
            json!(null),
            json!({}),
            json!([{}]),
            json!([{ "log": "Qm" }]),
            json!([{ "log": "doc-vh:Qm", "includes": 3 }]),
            json!([{ "log": "doc-vh:Qm", "includes": "Qm" }]),
            json!([{ "log": "doc-vh:Qm", "withdrawn": "yes" }]),
            json!([{ "log": "doc-vh:Qm" }, { "log": 1 }]),
        ] {
            assert!(!check(bad.clone()), "{bad}");
        }
    }

    #[test]
    fn the_publisher_of_a_list_cannot_change() {
        let entry = |did: &str| json!({ "publisherDid": did, "records": [] });
        let first = entry("did:vh:Qm?versionId=1-Qm");
        assert!(ListVh.check_state(&entry("did:vh:Qm"), &[&first]).is_ok());
        assert!(ListVh.check_state(&entry("did:vh:Qn"), &[&first]).is_err());
        assert!(ListVh.check_state(&json!({ "records": [] }), &[]).is_err());
    }
}
