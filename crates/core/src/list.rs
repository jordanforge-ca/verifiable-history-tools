//! The optional second level: a DID names one signed list, and the list names
//! each document by its permanent identifier.
//!
//! A document then counts only if the list names it. Its signing keys need not
//! be in the DID, so neither the DID nor the list changes when they do. A DID
//! that names no list is checked by the rules for its keys instead.
//!
//! The names and the rule are made up here. See "A signed list of documents" in
//! `OPEN-QUESTIONS.md`.
//!
//! The list is itself a `doc-vh` history. An entry's version record may hold
//!
//! ```json
//! { "records": [ { "log": "doc-vh:Qm…", "includes": "3-Qm…" } ] }
//! ```
//!
//! `includes` is optional. It records a good entry of that document's history,
//! so a copy without that entry is refused.

use serde_json::Value;

use crate::did_history::Listing;
use crate::docvh::{DocVh, PREFIX};
use crate::time::Time;
use crate::vhlog::{self, Log};

/// A saved copy of a list, with its approvals if it has any.
pub type ListFile<'a> = (&'a [u8], Option<&'a [u8]>);

/// An entry of a document's history that the list records as good.
#[derive(Debug, Clone)]
struct Recorded {
    number: u64,
    version_id: String,
}

/// What the list says about one document.
pub struct Registration {
    /// Set when the list does not settle it: the reason.
    unknown: Option<String>,
    recorded: Vec<Recorded>,
}

/// The list that a DID names, read from the copies given.
pub struct DocumentList {
    log: Log,
}

impl DocumentList {
    /// Finds the list named `name` among the copies. Other files are ignored.
    /// Copies that agree count as one, and the longest is used.
    pub fn find(name: &str, did: &str, files: &[ListFile<'_>], now: Time) -> Result<Self, String> {
        let mut chosen: Option<Log> = None;
        for (bytes, approvals) in files {
            let Ok(log) = vhlog::verify(bytes, *approvals, &DocVh, now) else {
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
        if log.entries[0].active_state["publisher"] != did {
            return Err(format!("the list does not name {did} as its publisher"));
        }
        Ok(DocumentList { log })
    }

    /// Why part of the list does not count, if so.
    pub fn problem(&self) -> Option<String> {
        if let Some(failure) = &self.log.failure {
            return Some(format!("the DID's list is broken from {failure}"));
        }
        (self.log.unread > 0).then(|| "part of the DID's list does not count".into())
    }

    /// What the list says about the document history with this SCID.
    pub fn registration(&self, scid: &str) -> Registration {
        let unknown = |why: String| Registration {
            unknown: Some(why),
            recorded: Vec::new(),
        };
        if let Some(problem) = self.problem() {
            return unknown(problem);
        }
        let mut named = false;
        let mut recorded = Vec::new();
        for entry in &self.log.entries {
            let Some(records) = entry.state.as_ref().and_then(|s| s.get("records")) else {
                continue;
            };
            let Some(records) = read_records(records) else {
                return unknown(format!(
                    "entry {} of the DID's list cannot be read",
                    entry.number
                ));
            };
            for (log, includes) in records {
                if log == scid {
                    named = true;
                    recorded.extend(includes);
                }
            }
        }
        Registration {
            unknown: (!named).then(|| {
                "the copy of the DID's list given does not name this document".to_string()
            }),
            recorded,
        }
    }
}

fn read_records(records: &Value) -> Option<Vec<(&str, Option<Recorded>)>> {
    records
        .as_array()?
        .iter()
        .map(|record| {
            let scid = record["log"].as_str()?.strip_prefix(PREFIX)?;
            let includes = match record.get("includes") {
                None => None,
                Some(id) => {
                    let id = id.as_str()?;
                    Some(Recorded {
                        number: id.split_once('-')?.0.parse().ok()?,
                        version_id: id.to_string(),
                    })
                }
            };
            Some((scid, includes))
        })
        .collect()
}

impl Registration {
    pub fn unknown(why: String) -> Self {
        Registration {
            unknown: Some(why),
            recorded: Vec::new(),
        }
    }

    /// Whether the list stands behind entry `number` of this copy of the
    /// document's history. Every entry the list records must be in it.
    pub fn lookup(&self, history: &Log, number: u64) -> Listing {
        if let Some(why) = &self.unknown {
            return Listing::CannotTell(why.clone());
        }
        let mut answer = Listing::Listed;
        for recorded in &self.recorded {
            let at = recorded.number;
            match history.entries.iter().find(|e| e.number == at) {
                Some(entry) if entry.version_id == recorded.version_id => {}
                Some(_) if number >= at => {
                    return Listing::NotListed(format!(
                        "the DID's list records a different entry {at} for this document"
                    ));
                }
                Some(_) => {
                    answer = Listing::CannotTell(format!(
                        "this copy of the history differs at entry {at} from the one the DID's list records"
                    ));
                }
                None => {
                    answer = Listing::CannotTell(format!(
                        "this copy of the history ends before entry {at}, which the DID's list records"
                    ));
                }
            }
        }
        answer
    }

    /// Whether the list itself records entry `number`, or a later one. Then no
    /// document key alone could have made it.
    pub fn records(&self, history: &Log, number: u64) -> bool {
        self.lookup(history, number) == Listing::Listed
            && self.recorded.iter().any(|r| r.number >= number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_record_that_cannot_be_read_is_never_skipped() {
        let read = |records: Value| read_records(&records).map(|r| r.len());
        assert_eq!(read(json!([])), Some(0));
        assert_eq!(read(json!([{ "log": "doc-vh:Qm" }])), Some(1));
        assert_eq!(
            read(json!([{ "log": "doc-vh:Qm", "includes": "3-Qm" }])),
            Some(1)
        );
        for bad in [
            json!({}),
            json!([{}]),
            json!([{ "log": "Qm" }]),
            json!([{ "log": "doc-vh:Qm", "includes": 3 }]),
            json!([{ "log": "doc-vh:Qm", "includes": "Qm" }]),
            json!([{ "log": "doc-vh:Qm" }, { "log": 1 }]),
        ] {
            assert_eq!(read(bad.clone()), None, "{bad}");
        }
    }
}
