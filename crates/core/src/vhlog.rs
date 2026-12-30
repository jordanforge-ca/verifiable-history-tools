//! VH Log 0.1: reading and verifying a log.
//!
//! Follows "Processing the Log". An [`Extension`] adds the checks for one kind
//! of log. Nothing here knows about documents or DIDs.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;

use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value, json};

use crate::keys::{self, PublicKey};
use crate::time::{self, Duration, Time};

/// The rules an extension adds to VH Log.
pub trait Extension {
    /// Checks the `state` of a new entry, given the `state` of earlier entries.
    fn check_state(&self, state: &Value, earlier: &[&Value]) -> Result<(), String>;

    /// A verifier that does not implement the extension must ignore parameters
    /// it does not know. One that does must refuse them.
    fn ignores_unknown_parameters(&self) -> bool {
        false
    }

    /// The specification version parameter, and the prefix of its values. An
    /// extension may use its own in place of `specVersion`.
    fn version_parameter(&self) -> (&'static str, &'static str) {
        ("specVersion", "vh-log:")
    }
}

/// VH Log with no extension. It checks the log and nothing about `state`.
pub struct NoExtension;

impl Extension for NoExtension {
    fn check_state(&self, _state: &Value, _earlier: &[&Value]) -> Result<(), String> {
        Ok(())
    }

    fn ignores_unknown_parameters(&self) -> bool {
        true
    }
}

const TOLERANCE_SECONDS: i64 = 300;
/// Besides the specification version parameter.
const KNOWN_PARAMETERS: [&str; 7] = [
    "scid",
    "nextKeyHashes",
    "witness",
    "watchers",
    "deactivated",
    "ttl",
    "heartbeat",
];

#[derive(Debug, Clone)]
pub struct Entry {
    pub number: u64,
    pub version_id: String,
    pub version_time: Time,
    /// The `state` this entry sets, if it sets one.
    pub state: Option<Value>,
    /// The `state` in effect for this version.
    pub active_state: Value,
    pub parameters: Value,
    pub signers: Vec<PublicKey>,
    /// Witnesses whose approval this entry needs.
    witness: Option<WitnessRule>,
}

impl Entry {
    pub fn needs_witnesses(&self) -> bool {
        self.witness.is_some()
    }

    /// The hashes of the keys that may approve this entry.
    pub fn witness_ids(&self) -> &[String] {
        self.witness.as_ref().map_or(&[], |rule| &rule.ids)
    }
}

/// How many of which keys must approve. The keys are given by their hashes.
#[derive(Debug, Clone)]
pub struct WitnessRule {
    pub threshold: u64,
    ids: Vec<String>,
}

impl WitnessRule {
    /// How many of the keys approved `entries[index]`. A proof on a later entry
    /// also approves this one, because each entry fixes those before it.
    pub fn approvals(&self, entries: &[Entry], index: usize, given: &Approvals) -> u64 {
        let approvers: HashSet<&String> = entries[index..]
            .iter()
            .filter_map(|e| given.0.get(&e.version_id))
            .flatten()
            .filter(|hash| self.ids.contains(hash))
            .collect();
        approvers.len() as u64
    }
}

/// `versionId` -> hashes of the keys that validly approved it.
#[derive(Default)]
pub struct Approvals(BTreeMap<String, Vec<String>>);

impl Approvals {
    /// Reads witness proof files. Proofs that do not verify are left out.
    pub fn read(entries: &[Entry], files: &[&[u8]]) -> Self {
        let mut approvals = Approvals::default();
        for record in files
            .iter()
            .filter_map(|file| serde_json::from_slice::<Vec<Value>>(file).ok())
            .flatten()
        {
            let Some(version_id) = record.get("versionId").and_then(Value::as_str) else {
                continue;
            };
            if !entries.iter().any(|e| e.version_id == version_id) {
                continue;
            }
            let data = json!({ "versionId": version_id });
            for proof in record
                .get("proof")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let Ok(key) = keys::verify_proof(proof, &data) {
                    approvals
                        .0
                        .entry(version_id.to_string())
                        .or_default()
                        .push(keys::multihash(key.multikey.as_bytes()));
                }
            }
        }
        approvals
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// Version number (line number) of the first entry that failed.
    pub number: u64,
    pub reason: String,
    /// The entry uses a specification version this code does not support.
    pub unsupported: bool,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "entry {}: {}", self.number, self.reason)
    }
}

/// A log whose first entry verified.
#[derive(Debug, Clone)]
pub struct Log {
    pub scid: String,
    /// The valid entries: all those before the first failure.
    pub entries: Vec<Entry>,
    pub failure: Option<Failure>,
    pub deactivated: bool,
    pub heartbeat_missed: bool,
    /// When the next entry is due, if the log promises regular entries.
    pub heartbeat_deadline: Option<Time>,
    /// Lines after the last valid entry that were not accepted.
    pub unread: usize,
    /// No further entry can be signed (`nextKeyHashes` is empty).
    pub closed: bool,
    pub ignored_parameters: BTreeSet<String>,
    /// The raw bytes of the lines of the valid entries, for comparing copies.
    pub lines: Vec<Vec<u8>>,
}

#[derive(Default, Clone)]
struct Context {
    scid: String,
    next_key_hashes: Vec<String>,
    witness: Option<WitnessRule>,
    heartbeat: Option<Duration>,
    used_keys: HashSet<String>,
    had_post_quantum: bool,
    deactivated: bool,
    previous_version_id: String,
    previous_time: Option<Time>,
}

enum EntryError {
    Invalid(String),
    Unsupported(String),
    /// Valid, but after the previous heartbeat deadline.
    Late,
}

impl From<String> for EntryError {
    fn from(reason: String) -> Self {
        EntryError::Invalid(reason)
    }
}

impl From<&str> for EntryError {
    fn from(reason: &str) -> Self {
        EntryError::Invalid(reason.to_string())
    }
}

/// Splits a JSON Lines file. A final line feed does not start another line.
pub fn split_lines(log: &[u8]) -> Vec<&[u8]> {
    let mut lines: Vec<&[u8]> = log.split(|b| *b == b'\n').collect();
    if lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines
}

/// Verifies a log. `Err` means not even the first entry is valid.
pub fn verify(
    log: &[u8],
    witness_proofs: Option<&[u8]>,
    extension: &dyn Extension,
    now: Time,
) -> Result<Log, Failure> {
    let lines = split_lines(log);
    let mut context = Context::default();
    let mut entries: Vec<Entry> = Vec::new();
    let mut failure = None;
    let mut heartbeat_missed = false;
    let mut ignored = BTreeSet::new();
    let mut deadline = None;

    for (index, line) in lines.iter().enumerate() {
        let number = index as u64 + 1;
        let states: Vec<&Value> = entries.iter().filter_map(|e| e.state.as_ref()).collect();
        match process_entry(
            line,
            number,
            &context,
            &states,
            extension,
            now,
            &mut ignored,
        ) {
            Ok((entry, next)) => {
                deadline = next.heartbeat.and_then(|h| h.add_to(entry.version_time));
                context = next;
                entries.push(entry);
            }
            Err(EntryError::Late) => {
                heartbeat_missed = true;
                break;
            }
            Err(EntryError::Invalid(reason)) => {
                failure = Some(Failure {
                    number,
                    reason,
                    unsupported: false,
                });
                break;
            }
            Err(EntryError::Unsupported(reason)) => {
                failure = Some(Failure {
                    number,
                    reason,
                    unsupported: true,
                });
                break;
            }
        }
    }

    if let Some((index, reason)) = first_unwitnessed(&entries, witness_proofs) {
        failure = Some(Failure {
            number: index as u64 + 1,
            reason,
            unsupported: false,
        });
        entries.truncate(index);
        heartbeat_missed = false;
        deadline = deadline_after(&entries);
    }

    if entries.is_empty() {
        return Err(failure.unwrap_or(Failure {
            number: 1,
            reason: "the log has no entries".into(),
            unsupported: false,
        }));
    }

    if deadline.is_some_and(|d| now > d + chrono::TimeDelta::seconds(TOLERANCE_SECONDS)) {
        heartbeat_missed = true;
    }

    let last = &entries[entries.len() - 1];
    let parameter_of_last = |name: &str| {
        entries
            .iter()
            .rev()
            .find_map(|e| e.parameters.get(name))
            .cloned()
    };
    Ok(Log {
        scid: context.scid.clone(),
        deactivated: heartbeat_missed || last.parameters.get("deactivated") == Some(&json!(true)),
        heartbeat_missed,
        heartbeat_deadline: deadline,
        unread: lines.len() - entries.len(),
        closed: parameter_of_last("nextKeyHashes") == Some(json!([])),
        ignored_parameters: ignored,
        lines: lines[..entries.len()].iter().map(|l| l.to_vec()).collect(),
        failure,
        entries,
    })
}

fn process_entry(
    line: &[u8],
    number: u64,
    context: &Context,
    earlier_states: &[&Value],
    extension: &dyn Extension,
    now: Time,
    ignored: &mut BTreeSet<String>,
) -> Result<(Entry, Context), EntryError> {
    let entry = strict_json(line)?;
    let object = entry.as_object().ok_or("the line is not a JSON object")?;
    if let Some(name) = object.keys().find(|k| {
        !["versionId", "versionTime", "parameters", "state", "proof"].contains(&k.as_str())
    }) {
        return Err(format!("unknown entry property '{name}'").into());
    }
    let first = number == 1;
    let mut next = context.clone();

    // Step 1: parameters.
    let parameters = object
        .get("parameters")
        .and_then(Value::as_object)
        .ok_or("parameters is missing or not an object")?;
    let version_parameter = extension.version_parameter();
    check_specification_version(parameters, first, version_parameter)?;
    let mut new_next_key_hashes = None;
    let mut new_witness = None;
    for (name, value) in parameters {
        if name == version_parameter.0 {
            continue;
        }
        if !KNOWN_PARAMETERS.contains(&name.as_str()) {
            if extension.ignores_unknown_parameters() {
                ignored.insert(name.clone());
                continue;
            }
            return Err(format!("parameter '{name}' is not defined").into());
        }
        let bad = || EntryError::Invalid(format!("parameter '{name}' has a bad value"));
        match name.as_str() {
            "scid" => {
                if !first {
                    return Err("scid appears after the first entry".into());
                }
                next.scid = value.as_str().ok_or_else(bad)?.to_string();
            }
            "nextKeyHashes" => {
                let hashes = string_array(value).ok_or_else(bad)?;
                if !hashes.iter().all(|h| keys::is_sha256_multihash(h)) {
                    return Err(bad());
                }
                new_next_key_hashes = Some(hashes);
            }
            "witness" => new_witness = Some(parse_witness(value).ok_or_else(bad)?),
            "watchers" => {
                string_array(value).ok_or_else(bad)?;
            }
            "deactivated" => next.deactivated = value.as_bool().ok_or_else(bad)?,
            "ttl" => {
                value
                    .as_u64()
                    .filter(|t| *t <= i32::MAX as u64)
                    .ok_or_else(bad)?;
            }
            "heartbeat" => {
                next.heartbeat = Some(value.as_str().and_then(Duration::parse).ok_or_else(bad)?);
            }
            _ => unreachable!("listed in KNOWN_PARAMETERS"),
        }
    }
    if first && next.scid.is_empty() {
        return Err("the first entry has no scid".into());
    }

    // Step 2: every proof is valid and from an authorized key.
    let proofs = object
        .get("proof")
        .and_then(Value::as_array)
        .filter(|p| !p.is_empty())
        .ok_or("the entry has no proof array")?;
    let mut unsigned = object.clone();
    unsigned.remove("proof");
    let unsigned = Value::Object(unsigned);
    let mut signers: Vec<PublicKey> = Vec::new();
    for proof in proofs {
        let key = keys::verify_proof(proof, &unsigned)?;
        if signers.iter().any(|k| k.multikey == key.multikey) {
            return Err("one key signed two proofs on the entry".into());
        }
        if !first
            && !context
                .next_key_hashes
                .contains(&keys::multihash(key.multikey.as_bytes()))
        {
            return Err("signed by a key that is not authorized for this entry".into());
        }
        signers.push(key);
    }

    // Step 3: the SCID binds the first entry and its signing keys.
    if first {
        verify_scid(&unsigned, &next.scid, &signers)?;
        next.previous_version_id = next.scid.clone();
    }

    // Step 4: versionId.
    let version_id = object
        .get("versionId")
        .and_then(Value::as_str)
        .ok_or("versionId is missing")?;
    let (version_number, hash) = version_id.split_once('-').ok_or("versionId has no dash")?;
    if version_number != number.to_string() {
        return Err(format!(
            "version number is {version_number}, expected {number}. An entry is missing, repeated or out of order"
        )
        .into());
    }
    let mut hashed = unsigned.clone();
    hashed["versionId"] = json!(context_previous(&next, context, first));
    if keys::jcs_hash(&hashed)? != hash {
        return Err(
            "the entry hash does not match. The entry, or one before it, was changed".into(),
        );
    }

    // Step 5: versionTime.
    let version_time = object
        .get("versionTime")
        .and_then(Value::as_str)
        .and_then(time::parse_version_time)
        .ok_or("versionTime is not a UTC time in whole seconds")?;
    if context.previous_time.is_some_and(|p| version_time <= p) {
        return Err("versionTime is not later than the previous entry's".into());
    }
    if version_time > now + chrono::TimeDelta::seconds(TOLERANCE_SECONDS) {
        return Err("versionTime is in the future".into());
    }

    // Step 6: state.
    let state = object.get("state");
    if first && state.is_none() {
        return Err("the first entry has no state".into());
    }
    if let Some(state) = state {
        if !state.is_object() {
            return Err("state is not a JSON object".into());
        }
        extension.check_state(state, earlier_states)?;
    }

    // Step 7: key commitments.
    next.used_keys
        .extend(signers.iter().map(|k| k.multikey.clone()));
    if first && new_next_key_hashes.is_none() {
        return Err("the first entry has no nextKeyHashes".into());
    }
    if let Some(hashes) = new_next_key_hashes {
        let used: HashSet<String> = next
            .used_keys
            .iter()
            .map(|k| keys::multihash(k.as_bytes()))
            .collect();
        if hashes.iter().any(|h| used.contains(h)) {
            return Err("nextKeyHashes lists a key that has already signed".into());
        }
        next.next_key_hashes = hashes;
    }

    // Step 8: post-quantum proofs cannot be dropped.
    let post_quantum = signers.iter().any(|k| k.algorithm.is_post_quantum());
    if context.had_post_quantum && !post_quantum {
        return Err(
            "no post-quantum proof, although an earlier entry had one. It cannot be dropped".into(),
        );
    }
    next.had_post_quantum |= post_quantum;

    // Step 9: nothing follows deactivation.
    if context.deactivated {
        return Err("an entry follows the one that deactivated the log".into());
    }

    // Step 10: heartbeat.
    if let (Some(heartbeat), Some(previous)) = (context.heartbeat, context.previous_time)
        && heartbeat
            .add_to(previous)
            .is_some_and(|d| version_time >= d)
    {
        return Err(EntryError::Late);
    }
    if let (Some(old), Some(new)) = (context.heartbeat, next.heartbeat)
        && new.add_to(version_time) > old.add_to(version_time)
    {
        return Err("heartbeat was made longer".into());
    }

    // Which witnesses must approve this entry. A replacement takes effect after
    // the entry; turning witnesses on takes effect at once.
    let required = match (&context.witness, &new_witness) {
        (Some(active), _) => Some(active.clone()),
        (None, Some(Some(new))) => Some(new.clone()),
        _ => None,
    };
    if let Some(new) = new_witness {
        next.witness = new;
    }

    let active_state = match state {
        Some(state) => state.clone(),
        None => earlier_states
            .last()
            .map(|s| (*s).clone())
            .ok_or("no state is in effect")?,
    };
    next.previous_version_id = version_id.to_string();
    next.previous_time = Some(version_time);

    Ok((
        Entry {
            number,
            version_id: version_id.to_string(),
            version_time,
            state: state.cloned(),
            active_state,
            parameters: Value::Object(parameters.clone()),
            signers,
            witness: required,
        },
        next,
    ))
}

/// The heartbeat deadline of the last of these entries.
fn deadline_after(entries: &[Entry]) -> Option<Time> {
    let heartbeat = entries
        .iter()
        .rev()
        .find_map(|e| e.parameters.get("heartbeat"))?;
    Duration::parse(heartbeat.as_str()?)?.add_to(entries.last()?.version_time)
}

fn context_previous<'a>(next: &'a Context, context: &'a Context, first: bool) -> &'a str {
    if first {
        &next.scid
    } else {
        &context.previous_version_id
    }
}

fn check_specification_version(
    parameters: &Map<String, Value>,
    first: bool,
    (name, prefix): (&str, &str),
) -> Result<(), EntryError> {
    let Some(value) = parameters.get(name) else {
        return if first {
            Err(format!("the first entry has no {name}").into())
        } else {
            Ok(())
        };
    };
    let number = |s: &str| {
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'))
    };
    let version = value.as_str().and_then(|v| v.strip_prefix(prefix));
    let well_formed = version
        .and_then(|v| v.split_once('.'))
        .is_some_and(|(major, minor)| number(major) && number(minor));
    match version {
        Some("1.0") => Ok(()),
        Some(other) if well_formed => Err(EntryError::Unsupported(format!(
            "specification version {prefix}{other} is not supported"
        ))),
        _ => Err(format!("{name} is malformed").into()),
    }
}

fn verify_scid(unsigned: &Value, scid: &str, signers: &[PublicKey]) -> Result<(), String> {
    if !keys::is_sha256_multihash(scid) {
        return Err("scid is not a SHA-256 multihash".into());
    }
    let mut multikeys: Vec<&str> = signers.iter().map(|k| k.multikey.as_str()).collect();
    multikeys.sort_unstable();
    let text = serde_json::to_string(unsigned).map_err(|e| e.to_string())?;
    let mut preliminary: Value =
        serde_json::from_str(&text.replace(scid, "{SCID}")).map_err(|e| e.to_string())?;
    preliminary["versionId"] = json!(multikeys.join(" "));
    if keys::jcs_hash(&preliminary)? != scid {
        return Err(
            "the SCID does not match the first entry and its signing keys. It was changed or re-signed"
                .into(),
        );
    }
    Ok(())
}

fn string_array(value: &Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|v| v.as_str().map(str::to_string))
        .collect()
}

/// `Some(None)` is `{}`: no witnesses. `None` is malformed.
pub fn parse_witness(value: &Value) -> Option<Option<WitnessRule>> {
    let object = value.as_object()?;
    if object.is_empty() {
        return Some(None);
    }
    if object.len() != 2 {
        return None;
    }
    let threshold = object.get("threshold")?.as_u64()?;
    let ids = object
        .get("witnesses")?
        .as_array()?
        .iter()
        .map(|w| Some(w.get("id")?.as_str()?.to_string()))
        .collect::<Option<Vec<_>>>()?;
    let distinct: HashSet<&String> = ids.iter().collect();
    if ids.is_empty()
        || distinct.len() != ids.len()
        || threshold < 1
        || threshold > ids.len() as u64
    {
        return None;
    }
    Some(Some(WitnessRule { threshold, ids }))
}

/// The first entry without enough witness approvals, if any.
fn first_unwitnessed(entries: &[Entry], proofs: Option<&[u8]>) -> Option<(usize, String)> {
    entries.iter().find(|e| e.witness.is_some())?;

    let files: Vec<&[u8]> = proofs.into_iter().collect();
    let approvals = Approvals::read(entries, &files);
    for (index, entry) in entries.iter().enumerate() {
        let Some(rule) = &entry.witness else {
            continue;
        };
        let given = rule.approvals(entries, index, &approvals);
        if given < rule.threshold {
            return Some((
                index,
                format!(
                    "needs approval from {} witness(es) but has {given}",
                    rule.threshold
                ),
            ));
        }
    }
    None
}

/// Parses one JSON value, refusing duplicate member names.
pub fn strict_json(bytes: &[u8]) -> Result<Value, String> {
    serde_json::from_slice::<Strict>(bytes)
        .map(|s| s.0)
        .map_err(|e| format!("not valid JSON: {e}"))
}

struct Strict(Value);

impl<'de> Deserialize<'de> for Strict {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Strict;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON value")
            }
            fn visit_bool<E>(self, v: bool) -> Result<Strict, E> {
                Ok(Strict(v.into()))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Strict, E> {
                Ok(Strict(v.into()))
            }
            fn visit_u64<E>(self, v: u64) -> Result<Strict, E> {
                Ok(Strict(v.into()))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Strict, E> {
                Ok(Strict(v.into()))
            }
            fn visit_str<E>(self, v: &str) -> Result<Strict, E> {
                Ok(Strict(v.into()))
            }
            fn visit_unit<E>(self) -> Result<Strict, E> {
                Ok(Strict(Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Strict, A::Error> {
                let mut out = Vec::new();
                while let Some(Strict(v)) = seq.next_element()? {
                    out.push(v);
                }
                Ok(Strict(Value::Array(out)))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Strict, A::Error> {
                let mut out = Map::new();
                while let Some((k, Strict(v))) = map.next_entry::<String, Strict>()? {
                    if out.insert(k.clone(), v).is_some() {
                        return Err(de::Error::custom(format!("duplicate member '{k}'")));
                    }
                }
                Ok(Strict(Value::Object(out)))
            }
        }
        deserializer.deserialize_any(V)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_members_are_refused() {
        assert!(strict_json(br#"{"a":1,"a":2}"#).is_err());
        assert!(strict_json(br#"{"a":{"b":1,"b":1}}"#).is_err());
        assert!(strict_json(br#"{"a":[1,2],"b":null}"#).is_ok());
    }

    #[test]
    fn only_the_final_line_feed_is_ignored() {
        assert_eq!(split_lines(b"a\nb\n").len(), 2);
        assert_eq!(split_lines(b"a\nb").len(), 2);
        assert_eq!(split_lines(b"a\n\nb\n").len(), 3);
    }
}
