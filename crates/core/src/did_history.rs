//! A DID history read from saved bytes, and the question it has to answer: did
//! this DID list this key at this time?
//!
//! A `did:webvh` history is verified by `didwebvh-rs`. A `did:vh` history is a
//! VH Log, so it is verified by [`crate::vhlog`] with the rules in
//! [`crate::didvh`].

use didwebvh_rs::{
    DIDWebVHState, TruncationReason,
    log_entry::LogEntryMethods,
    log_entry_state::{LogEntryState, LogEntryValidationStatus},
};
use serde_json::{Value, json};

use crate::didvh::{self, DidVh};
use crate::keys::{self, PublicKey};
use crate::list;
use crate::time::{self, Time};
use crate::vhlog::{self, WitnessRule, parse_witness};

/// The type of the service that names approvers. A made-up, provisional name.
const DOCUMENT_APPROVERS: &str = "DocumentApprovers";
/// The type of the service that names the DID's list. Also made up.
const DOCUMENT_LIST: &str = "DocumentList";

struct DidVersion {
    id: String,
    time: Time,
    document: Value,
    deactivated: bool,
}

pub struct DidHistory {
    /// The self-certifying identifier fixed by the first entry.
    scid: String,
    versions: Vec<DidVersion>,
    /// Why later entries were not accepted, and the time the first of them claims.
    pub problem: Option<(String, Time)>,
    /// When a `did:vh` history promised its next entry by. From then on, this
    /// copy says nothing.
    speaks_until: Option<Time>,
    /// That time has passed.
    pub heartbeat_missed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listing {
    Listed,
    NotListed(String),
    CannotTell(String),
}

impl DidHistory {
    /// Reads and verifies a `did.jsonl`, keeping the entries that verify. Its
    /// first entry says which DID method it follows.
    pub fn load(log: &[u8], witness_files: &[&[u8]], now: Time) -> Result<Self, String> {
        match didvh::did_of(log) {
            Some(did) => Self::load_did_vh(log, witness_files, &DidVh { did }, now),
            None => Self::load_did_webvh(log, witness_files),
        }
    }

    fn load_did_vh(
        bytes: &[u8],
        witness_files: &[&[u8]],
        method: &DidVh,
        now: Time,
    ) -> Result<Self, String> {
        let witnesses =
            serde_json::to_vec(&merge_witness_files(witness_files)?).map_err(|e| e.to_string())?;
        let log = vhlog::verify(bytes, Some(&witnesses), method, now)
            .map_err(|e| format!("the DID history does not verify: {e}"))?;
        let problem = log.failure.as_ref().map(|failure| {
            let refused = vhlog::split_lines(bytes)[log.entries.len()];
            let claimed = serde_json::from_slice::<Value>(refused)
                .ok()
                .and_then(|e| time::parse_version_time(e["versionTime"].as_str()?))
                .unwrap_or(Time::MIN_UTC);
            (failure.to_string(), claimed)
        });
        let versions: Vec<DidVersion> = log
            .entries
            .iter()
            .map(|e| DidVersion {
                id: e.version_id.clone(),
                time: e.version_time,
                document: e.active_state.clone(),
                deactivated: e.parameters["deactivated"] == true,
            })
            .collect();
        let closed = versions.last().is_some_and(|v| v.deactivated);
        Ok(DidHistory {
            scid: log.scid,
            versions,
            problem,
            speaks_until: log.heartbeat_deadline,
            heartbeat_missed: log.heartbeat_missed && !closed,
        })
    }

    fn load_did_webvh(log: &[u8], witness_files: &[&[u8]]) -> Result<Self, String> {
        let text = std::str::from_utf8(log).map_err(|_| "the DID history is not UTF-8")?;
        let entries = DIDWebVHState::parse_log_entries(text)
            .map_err(|e| format!("the DID history cannot be read: {e}"))?;
        let witness_records = merge_witness_files(witness_files)?;

        let mut problem: Option<String> = None;
        // `didwebvh-rs` fails the whole log when an entry lacks approvals, so
        // drop entries from the end until the rest is accepted.
        for length in (1..=entries.len()).rev() {
            let state = match validate(&entries[..length], &witness_records) {
                Ok((state, truncated)) => {
                    problem = truncated.or(problem);
                    state
                }
                Err(reason) => {
                    problem = Some(reason);
                    continue;
                }
            };
            let versions: Vec<DidVersion> = state
                .log_entries()
                .iter()
                .map(|e| DidVersion {
                    id: e.log_entry.get_version_id().to_string(),
                    time: e.log_entry.get_version_time().into(),
                    document: e.get_state().clone(),
                    deactivated: e.validated_parameters.deactivated == Some(true),
                })
                .collect();
            let scid = state
                .log_entries()
                .first()
                .and_then(|e| e.validated_parameters.scid.as_deref())
                .ok_or("the DID history has no SCID")?
                .to_string();
            let problem = problem.map(|reason| {
                let at = entries
                    .get(versions.len())
                    .map(|e| e.log_entry.get_version_time().into())
                    .unwrap_or(Time::MIN_UTC);
                (reason, at)
            });
            return Ok(DidHistory {
                scid,
                versions,
                problem,
                speaks_until: None,
                heartbeat_missed: false,
            });
        }
        Err(problem.unwrap_or_else(|| "the DID history is empty".into()))
    }

    /// Whether this is the history of `did`. The DID's SCID must be the one
    /// this history was created with, so another history cannot claim the name
    /// by writing it in its own DID document.
    pub fn is_for(&self, did: &str) -> bool {
        did.split(':').nth(2) == Some(self.scid.as_str())
            && self.versions.iter().any(|v| v.document["id"] == did)
    }

    /// The history to use for `did`, out of all those given. Copies that agree
    /// count as one, and the longest is used. Copies that disagree show a fork.
    pub fn select<'a>(
        histories: impl IntoIterator<Item = &'a DidHistory>,
        did: &str,
    ) -> Result<&'a DidHistory, String> {
        let mut chosen: Option<&DidHistory> = None;
        for history in histories.into_iter().filter(|h| h.is_for(did)) {
            let Some(best) = chosen else {
                chosen = Some(history);
                continue;
            };
            if best
                .versions
                .iter()
                .zip(&history.versions)
                .any(|(a, b)| a.id != b.id)
            {
                return Err(format!(
                    "two saved histories for {did} verify but disagree, so neither can be relied on"
                ));
            }
            let longer = history.versions.len() > best.versions.len()
                || (history.versions.len() == best.versions.len() && history.problem.is_some());
            if longer {
                chosen = Some(history);
            }
        }
        chosen.ok_or_else(|| format!("no usable DID history for {did} was given"))
    }

    /// The time of the last entry that verified.
    pub fn last_time(&self) -> Time {
        self.versions.last().map_or(Time::MIN_UTC, |v| v.time)
    }

    /// Whether `did` listed `key` under `assertionMethod` in the DID document
    /// as it stood at `at`.
    pub fn lookup(&self, did: &str, at: Time, key: &PublicKey) -> Listing {
        let when = time::format(at);
        let Some(version) = self.versions.iter().rev().find(|v| v.time <= at) else {
            return Listing::NotListed(format!("{did} did not exist yet on {when}"));
        };
        let listed = !version.deactivated
            && version.document["id"] == did
            && assertion_keys(&version.document).iter().any(|k| k == key);

        if listed {
            if let Some(why) = self.silent_at(at) {
                return Listing::CannotTell(why);
            }
            return match &self.problem {
                Some((reason, failed_at)) if at >= *failed_at => Listing::CannotTell(format!(
                    "the DID history has an entry that does not verify ({reason}), so what {did} listed on {when} is unknown"
                )),
                _ => Listing::Listed,
            };
        }
        // Nothing can follow a deactivation, so this holds for any later date.
        if version.deactivated {
            return Listing::NotListed(format!("{did} was deactivated before {when}"));
        }
        // Listed once and then removed. That is on record, so it stands.
        if self
            .versions
            .iter()
            .any(|v| v.time <= at && assertion_keys(&v.document).contains(key))
        {
            return Listing::NotListed(format!(
                "{did} had removed the signing key from assertionMethod by {when}"
            ));
        }
        // The DID may have added the key in an entry this copy does not have.
        if at > self.last_time() {
            let ends = time::format(self.last_time());
            let refused = self
                .problem
                .as_ref()
                .map_or_else(String::new, |(reason, _)| {
                    format!(". A later entry is there but does not count: {reason}")
                });
            return Listing::CannotTell(format!(
                "the DID history given ends on {ends}, before {when}, and does not list the signing key. {did} may have added it later{refused}"
            ));
        }
        Listing::NotListed(format!(
            "{did} did not list the signing key under assertionMethod on {when}"
        ))
    }

    /// Why this copy says nothing about `at`, when the DID promised a newer
    /// entry by then and the copy has none.
    fn silent_at(&self, at: Time) -> Option<String> {
        let until = self.speaks_until.filter(|until| at >= *until)?;
        (!self.versions.last().is_some_and(|v| v.deactivated)).then(|| {
            format!(
                "the DID promised a new entry by {}, and the DID history given has none. It is out of date, or the DID is no longer in use",
                time::format(until)
            )
        })
    }

    /// The same question for the DID version an entry cites. The version's
    /// identifier holds a hash, so nobody could know it before it existed.
    pub fn lookup_version(&self, version_id: &str, key: &PublicKey) -> Listing {
        match self.versions.iter().find(|v| v.id == version_id) {
            Some(v) if !v.deactivated && assertion_keys(&v.document).contains(key) => {
                Listing::Listed
            }
            Some(_) => Listing::NotListed(format!(
                "the DID version it cites, {version_id}, does not list the signing key"
            )),
            None => self.missing_version(version_id),
        }
    }

    /// The approvers this DID says its documents need, if any. The newest DID
    /// document counts, whatever date an entry claims for itself. Provisional:
    /// see "Approvers named in the DID" in `OPEN-QUESTIONS.md`.
    pub fn document_approvers(&self) -> Result<Option<WitnessRule>, String> {
        match self.only_service(DOCUMENT_APPROVERS) {
            Err(()) => Err("the DID names approvers for its documents twice".into()),
            Ok(None) => Ok(None),
            Ok(Some(service)) => parse_witness(&service["witness"])
                .ok_or_else(|| "the DID names approvers in a way that cannot be read".into()),
        }
    }

    /// The `list-vh:` name of the list of documents this DID names, if any. The
    /// newest DID document counts. Provisional: see "A signed list of
    /// documents" in `OPEN-QUESTIONS.md`.
    pub fn document_list(&self) -> Result<Option<&str>, String> {
        match self.only_service(DOCUMENT_LIST) {
            Err(()) => Err("the DID names more than one list of its documents".into()),
            Ok(None) => Ok(None),
            Ok(Some(service)) => match service["serviceEndpoint"]["log"].as_str() {
                Some(name) if name.starts_with(list::PREFIX) => Ok(Some(name)),
                _ => Err("the DID names a list in a way that cannot be read".into()),
            },
        }
    }

    /// The one service of this type in the newest DID document. `Err` when
    /// there is more than one.
    fn only_service(&self, kind: &str) -> Result<Option<&Value>, ()> {
        let newest = self.versions.iter().rev().find(|v| !v.deactivated);
        let mut services = newest
            .and_then(|v| v.document["service"].as_array())
            .into_iter()
            .flatten()
            .filter(|s| s["type"] == kind);
        match (services.next(), services.next()) {
            (_, Some(_)) => Err(()),
            (service, None) => Ok(service),
        }
    }

    /// For a DID that names a list: whether the DID was in use at `at`, and has
    /// the version cited, if one is. Keys do not matter here.
    pub fn in_use(&self, did: &str, at: Time, cited: Option<&str>) -> Listing {
        let when = time::format(at);
        if let Some((reason, _)) = &self.problem {
            return Listing::CannotTell(format!(
                "the DID history has an entry that does not verify ({reason}), so which list {did} names now is unknown"
            ));
        }
        match self.versions.iter().rev().find(|v| v.time <= at) {
            Some(v) if v.deactivated => {
                return Listing::NotListed(format!("{did} was deactivated before {when}"));
            }
            // The first entry must cite a DID version, which shows the order
            // without relying on a date.
            _ => {}
        }
        if let Some(why) = self.silent_at(at) {
            return Listing::CannotTell(why);
        }
        match cited {
            Some(id) if !self.versions.iter().any(|v| v.id == id) => self.missing_version(id),
            _ => Listing::Listed,
        }
    }

    /// The time of the DID version with this identifier.
    pub fn time_of(&self, version_id: &str) -> Option<Time> {
        let version = self.versions.iter().find(|v| v.id == version_id)?;
        Some(version.time)
    }

    /// The `versionId` of the newest entry this copy has.
    pub fn last_id(&self) -> &str {
        self.versions.last().map_or("", |v| &v.id)
    }

    /// Whether the DID listed a key under `assertionMethod` before it named its
    /// list. A copy from before then hides the list.
    pub fn listed_keys_before_list(&self) -> bool {
        self.versions
            .iter()
            .take_while(|v| !names_a(&v.document, DOCUMENT_LIST))
            .any(|v| !assertion_keys(&v.document).is_empty())
    }

    /// The answer for a cited DID version that this copy does not have.
    fn missing_version(&self, version_id: &str) -> Listing {
        let later = version_id
            .split_once('-')
            .and_then(|(number, _)| number.parse::<usize>().ok())
            .is_some_and(|number| number > self.versions.len());
        if later {
            Listing::CannotTell(format!(
                "the DID history given ends before the version it cites, {version_id}"
            ))
        } else {
            Listing::NotListed(format!(
                "the DID version it cites, {version_id}, is not in the DID history"
            ))
        }
    }

    /// Whether the newest DID document we hold still lists the key.
    pub fn lists_now(&self, key: &PublicKey) -> bool {
        self.versions
            .last()
            .is_some_and(|v| !v.deactivated && assertion_keys(&v.document).contains(key))
    }
}

fn validate(
    entries: &[LogEntryState],
    witness_records: &[Value],
) -> Result<(DIDWebVHState, Option<String>), String> {
    let mut state = DIDWebVHState::default();
    let mut fresh = entries.to_vec();
    for entry in &mut fresh {
        entry.validation_status = LogEntryValidationStatus::NotValidated;
    }
    *state.log_entries_mut() = fresh;

    // Only proofs for entries of this log. A proof for another log must not
    // hide this log's proof from the same witness.
    let records: Vec<&Value> = witness_records
        .iter()
        .filter(|r| {
            let id = r["versionId"].as_str().unwrap_or_default();
            entries.iter().any(|e| e.log_entry.get_version_id() == id)
        })
        .collect();
    if !records.is_empty() {
        let proofs = serde_json::to_string(&records).map_err(|e| e.to_string())?;
        state.set_witness_proofs(
            DIDWebVHState::parse_witness_proofs(&proofs).map_err(|e| e.to_string())?,
        );
    }

    let report = state.validate().map_err(|e| e.to_string())?;
    let truncated = report.truncated.map(|t| match t {
        TruncationReason::VerificationFailed {
            at_version_id,
            error,
            ..
        } => format!("entry {at_version_id} was rejected: {error}"),
        other => format!("entry {} was rejected", other.at_version_id()),
    });
    Ok((state, truncated))
}

fn merge_witness_files(files: &[&[u8]]) -> Result<Vec<Value>, String> {
    let mut merged: Vec<Value> = Vec::new();
    for file in files {
        let records: Vec<Value> = serde_json::from_slice(file)
            .map_err(|e| format!("a DID witness file cannot be read: {e}"))?;
        for record in records {
            let proofs = record["proof"].as_array().cloned().unwrap_or_default();
            match merged
                .iter_mut()
                .find(|m| m["versionId"] == record["versionId"])
            {
                Some(existing) => {
                    if let Some(list) = existing["proof"].as_array_mut() {
                        list.extend(proofs);
                    }
                }
                None => {
                    merged.push(json!({ "versionId": record["versionId"], "proof": proofs }));
                }
            }
        }
    }
    Ok(merged)
}

fn names_a(document: &Value, kind: &str) -> bool {
    let services = document["service"].as_array();
    services.is_some_and(|all| all.iter().any(|s| s["type"] == kind))
}

/// Keys under `assertionMethod`, given as references or embedded objects.
fn assertion_keys(document: &Value) -> Vec<PublicKey> {
    let id = document["id"].as_str().unwrap_or_default();
    let absolute = |reference: &str| match reference.strip_prefix('#') {
        Some(fragment) => format!("{id}#{fragment}"),
        None => reference.to_string(),
    };
    let methods: Vec<&Value> = document["verificationMethod"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    document["assertionMethod"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| match item {
            Value::String(reference) => methods
                .iter()
                .find(|m| {
                    m["id"]
                        .as_str()
                        .is_some_and(|i| absolute(i) == absolute(reference))
                })
                .copied(),
            embedded => Some(embedded),
        })
        .filter_map(|method| method["publicKeyMultibase"].as_str())
        .filter_map(|multikey| keys::key_from_multikey(multikey).ok())
        .collect()
}
