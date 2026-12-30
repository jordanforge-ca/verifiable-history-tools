//! Answers the five questions.

use serde_json::Value;

use crate::did_history::{DidHistory, Listing};
use crate::docvh::{self, DocVh, Register};
use crate::keys;
use crate::list::{DocumentList, ListFile, Registration};
use crate::policy::{
    Policies, Publisher, Signing, did_history_ends_warning, first_key_listed_before_history,
};
use crate::report::{
    Answer, ApprovalCount, Change, ConfirmedBy, CopyInfo, Finding, Questions, ReliedOn, Report,
    Warning,
};
use crate::time::{self, Time};
use crate::vhlog::{self, Approvals, Entry, Log};

/// Which version the reader is asking about.
#[derive(Debug, Clone, Default)]
pub enum Want {
    #[default]
    Latest,
    Version(String),
    AppliedOn(Time),
}

/// Extra material beyond the four kinds of file. New kinds can be added here
/// without changing how the checker is called.
#[non_exhaustive]
pub enum Evidence<'a> {
    /// Another saved copy of the document history.
    OtherHistory(&'a [u8]),
}

pub struct CheckInput<'a> {
    pub document: &'a [u8],
    pub media_type: &'a str,
    pub history: &'a [u8],
    pub history_witness: Option<&'a [u8]>,
    /// More approval files, for the approvers that a DID names.
    pub approvals: Vec<&'a [u8]>,
    pub did_histories: Vec<&'a [u8]>,
    pub did_witnesses: Vec<&'a [u8]>,
    /// Copies of the list of documents, for a DID that names one. Other files
    /// may be among them.
    pub lists: Vec<ListFile<'a>>,
    pub want: Want,
    /// The `doc-vh:<SCID>` the reader expects the history to be.
    pub log_id: Option<&'a str>,
    /// The DID the reader expects to have published the document.
    pub expected_did: Option<&'a str>,
    pub now: Time,
    pub evidence: Vec<Evidence<'a>>,
}

/// What stands between one entry and the DID it names. In `listing`, "listed"
/// means the DID stands behind the entry: through its keys, or its list.
struct EntryLink {
    did: Option<String>,
    listing: Listing,
}

/// The list of documents, when the DID names one.
struct ByList {
    name: Option<String>,
    list: Result<DocumentList, String>,
    registration: Registration,
}

/// Follows the DID that the history's first entry names to its list. `None`
/// when that DID names no list, so its keys decide.
fn by_list(
    input: &CheckInput<'_>,
    log: &Log,
    histories: &[Result<DidHistory, String>],
    policies: &Policies,
) -> Option<ByList> {
    let did = policies.naming.publisher(&log.entries[0].active_state)?.did;
    let history = select(histories, &did).ok()?;
    let (name, list) = match history.document_list() {
        Ok(None) => return None,
        Ok(Some(name)) => (
            Some(name.to_string()),
            DocumentList::find(
                name,
                &did,
                |version| history.time_of(version).is_some(),
                &input.lists,
                input.now,
            ),
        ),
        Err(why) => (None, Err(why)),
    };
    let registration = match &list {
        Ok(list) => list.registration(&log.scid),
        Err(why) => Registration::unknown(why.clone()),
    };
    Some(ByList {
        name,
        list,
        registration,
    })
}

pub fn check(input: &CheckInput<'_>, policies: &Policies) -> Report {
    let mut warnings = Vec::new();

    let mut log = match read_history(input, &mut warnings) {
        Ok(log) => log,
        Err(reason) => return unusable_history(reason, warnings),
    };
    if let Err(reason) = apply_evidence(input, &mut log, &mut warnings) {
        return unusable_history(reason, warnings);
    }
    note_log_state(&log, &mut warnings);

    let did_histories: Vec<Result<DidHistory, String>> = input
        .did_histories
        .iter()
        .map(|bytes| DidHistory::load(bytes, &input.did_witnesses, input.now))
        .collect();
    for history in &did_histories {
        match history {
            Ok(DidHistory {
                problem: Some((reason, _)),
                ..
            }) => warnings.push(Warning::new(
                "did-history-has-invalid-entries",
                format!("Part of a DID history does not count: {reason}"),
            )),
            Err(reason) => warnings.push(Warning::new("did-history-unusable", reason.clone())),
            Ok(DidHistory {
                heartbeat_missed: true,
                ..
            }) => warnings.push(Warning::new(
                "did-heartbeat-missed",
                "The DID promised regular entries, and the DID history given has stopped. It is out of date, or the DID is no longer in use.",
            )),
            Ok(_) => {}
        }
    }

    let by_list = by_list(input, &log, &did_histories, policies);
    let links: Vec<EntryLink> = log
        .entries
        .iter()
        .map(|entry| link_entry(entry, &log, &did_histories, by_list.as_ref(), policies))
        .collect();
    if let Some(started) = &links[0].did
        && links.iter().flat_map(|l| &l.did).any(|did| did != started)
    {
        warnings.push(Warning::new(
            "publisher-changed",
            "A later entry names a different DID. The first entry fixes the publisher, so that entry does not count as published by either.",
        ));
    }

    let hash = keys::multihash(input.document);
    let recorded = log.entries.iter().position(|e| {
        e.state
            .as_ref()
            .is_some_and(|s| docvh::file_hashes(s).contains(&hash.as_str()))
    });
    let register = Register::build(&log.entries);

    let found = recorded.map(|i| (i, &log.entries[i]));
    let approvals = match &by_list {
        Some(_) => None,
        None => links[0]
            .did
            .as_deref()
            .and_then(|did| approvals(input, &log, recorded, did, &did_histories)),
    };

    let copy = recorded.map(|index| {
        let entry = &log.entries[index];
        let record = entry.state.as_ref().expect("found by its files");
        let version = record["version"].as_str().unwrap_or_default().to_string();
        if let Some(listed) = docvh::media_type(record, &hash)
            && listed != input.media_type
        {
            warnings.push(Warning::new(
                "media-type-differs",
                format!(
                    "The history lists these bytes as {listed}, not {}.",
                    input.media_type
                ),
            ));
        }
        CopyInfo {
            status: register
                .get(&version)
                .map_or_else(String::new, |v| v.status.clone()),
            version,
            log_entry: entry.number,
            recorded_at: time::format(entry.version_time),
        }
    });

    let what = identify(input, &log, copy.as_ref(), &mut warnings);
    let version = which_version(input, &log, copy.as_ref(), &register);
    let (mut publisher, mut publisher_did) = publisher(
        input,
        &links,
        found,
        &did_histories,
        by_list.is_some(),
        policies,
        &mut warnings,
    );
    if publisher.answer == Answer::Yes
        && let Some(refused) = refusal(&approvals, publisher_did.as_deref(), input.expected_did)
    {
        (publisher, publisher_did) = (refused, None);
    }
    let recorded_by_list = publisher.answer == Answer::Yes
        && by_list.as_ref().is_some_and(|b| {
            found.is_some_and(|(_, entry)| b.registration.records(&log, entry.number))
        });
    let mut confirmed_by = Vec::new();
    if publisher.answer == Answer::Yes && approvals.is_some() {
        confirmed_by.push(ConfirmedBy::Approvers);
    }
    if recorded_by_list {
        confirmed_by.push(ConfirmedBy::List);
    }
    note_order(
        &log,
        links[0].did.as_deref(),
        &did_histories,
        policies,
        &mut warnings,
    );
    if let (Some(by_list), Some(did)) = (&by_list, &links[0].did) {
        note_list(by_list, did, &did_histories, &mut warnings);
    }
    if by_list.is_some() && publisher.answer == Answer::Yes && !recorded_by_list {
        warnings.push(Warning::new(
            "version-not-recorded-by-list",
            "The DID's list names this document but does not record this version. Someone holding a stolen document key could have made it.",
        ));
    }
    if by_list.is_none()
        && let Some(ends) = did_history_too_short(&log, &links, &did_histories)
        && !warnings
            .iter()
            .any(|w| w.code == "did-history-ends-before-entry")
    {
        warnings.push(did_history_ends_warning(ends));
    }
    let changes: Vec<Change> = log
        .entries
        .iter()
        .zip(&links)
        .enumerate()
        .map(|(index, (entry, link))| describe(entry, link, &log.entries[..index]))
        .collect();
    let changes_finding = all_changes(&log, &links, by_list.is_some());
    let saved_files = saved_files(&log, &links, &did_histories, by_list.as_ref());

    let relies_on_dates = changes_finding.answer == Answer::Yes
        || (matches!(input.want, Want::AppliedOn(_)) && version.answer == Answer::Yes);
    if relies_on_dates
        && !warnings
            .iter()
            .any(|w| w.code == "signing-time-unconfirmed")
    {
        warnings.push(signing_time_warning());
    }

    Report {
        experimental: true,
        questions: Questions {
            what,
            version,
            publisher,
            changes: changes_finding,
            saved_files,
        },
        copy,
        publisher_did,
        confirmed_by,
        approvals: approvals.and_then(Result::ok),
        did_entry: links[0].did.as_ref().and_then(|did| {
            let history = select(&did_histories, did).ok()?;
            Some(relied_on(history.last_id(), history.last_time()))
        }),
        list_entry: by_list.as_ref().and_then(|b| {
            let (version_id, at) = b.list.as_ref().ok()?.newest();
            Some(relied_on(version_id, at))
        }),
        document_list: by_list.and_then(|b| b.name),
        recorded_by_list,
        log_id: Some(format!("{}{}", docvh::PREFIX, log.scid)),
        changes,
        warnings,
    }
}

fn relied_on(version_id: &str, at: Time) -> ReliedOn {
    ReliedOn {
        version_id: version_id.to_string(),
        time: time::format(at),
    }
}

/// How many of the approvers that the DID names approved the recorded version.
/// `None` when it names none. `Err` when they cannot be read.
fn approvals(
    input: &CheckInput<'_>,
    log: &Log,
    recorded: Option<usize>,
    did: &str,
    histories: &[Result<DidHistory, String>],
) -> Option<Result<ApprovalCount, String>> {
    let rule = match select(histories, did).ok()?.document_approvers() {
        Ok(rule) => rule?,
        Err(why) => return Some(Err(why)),
    };
    let files: Vec<&[u8]> = input
        .history_witness
        .iter()
        .chain(&input.approvals)
        .copied()
        .collect();
    let given = recorded.map_or(0, |index| {
        rule.approvals(&log.entries, index, &Approvals::read(&log.entries, &files))
    });
    Some(Ok(ApprovalCount {
        needed: rule.threshold,
        given,
    }))
}

/// Why a publisher that the keys or the list show is still not a "yes".
fn refusal(
    approvals: &Option<Result<ApprovalCount, String>>,
    found: Option<&str>,
    expected: Option<&str>,
) -> Option<Finding> {
    if let (Some(found), Some(expected)) = (found, expected)
        && found != expected
    {
        return Some(Finding::no(format!(
            "{found} published it, not {expected}, the DID you expect"
        )));
    }
    match approvals {
        Some(Err(why)) => Some(Finding::cant_tell(why.clone())),
        Some(Ok(count)) if count.given < count.needed => Some(Finding::cant_tell(format!(
            "the DID says its documents need approval from {} approver(s), and this version has {}",
            count.needed, count.given
        ))),
        _ => None,
    }
}

/// A first entry dated before the DID version it cites has a false date.
fn note_order(
    log: &Log,
    did: Option<&str>,
    histories: &[Result<DidHistory, String>],
    policies: &Policies,
    warnings: &mut Vec<Warning>,
) {
    let first = &log.entries[0];
    let cited = policies.naming.publisher(&first.active_state);
    let cited = cited.and_then(|p| p.version_id);
    if let (Some(did), Some(cited)) = (did, cited)
        && let Ok(history) = select(histories, did)
        && history
            .time_of(&cited)
            .is_some_and(|at| first.version_time < at)
    {
        warnings.push(Warning::new(
            "dated-before-cited-did-version",
            "The first entry is dated before the DID version it cites, so that date can't be right.",
        ));
    }
}

fn note_list(
    by_list: &ByList,
    did: &str,
    histories: &[Result<DidHistory, String>],
    warnings: &mut Vec<Warning>,
) {
    if by_list.registration.withdrawn {
        warnings.push(Warning::new(
            "document-withdrawn",
            "The publisher took this document off its list.",
        ));
    }
    if by_list.list.as_ref().is_ok_and(DocumentList::ended) {
        warnings.push(Warning::new(
            "list-ended",
            "The DID's list was closed, or the copy given lacks an entry it promised. It says nothing about versions dated after that.",
        ));
    }
    let Ok(history) = select(histories, did) else {
        return;
    };
    if !matches!(history.document_approvers(), Ok(None)) {
        warnings.push(Warning::new(
            "approvers-not-used",
            "The DID names approvers for its documents and also a list. With a list, only the list's own approvers count.",
        ));
    }
    if history.listed_keys_before_list() {
        warnings.push(Warning::new(
            "keys-listed-before-list",
            "The DID listed keys before it named its list. A reader with a DID history from before then would not know about the list.",
        ));
    }
}

fn signing_time_warning() -> Warning {
    Warning::new(
        "signing-time-unconfirmed",
        "Cannot confirm when any entry was signed. All dates are the signers' own claims.",
    )
}

fn unusable_history(reason: String, warnings: Vec<Warning>) -> Report {
    let finding = || Finding::cant_tell(reason.clone());
    Report {
        experimental: true,
        questions: Questions {
            what: finding(),
            version: finding(),
            publisher: finding(),
            changes: finding(),
            saved_files: finding(),
        },
        copy: None,
        publisher_did: None,
        confirmed_by: Vec::new(),
        approvals: None,
        did_entry: None,
        list_entry: None,
        document_list: None,
        recorded_by_list: false,
        log_id: None,
        changes: Vec::new(),
        warnings,
    }
}

fn read_history(input: &CheckInput<'_>, warnings: &mut Vec<Warning>) -> Result<Log, String> {
    let log = vhlog::verify(input.history, input.history_witness, &DocVh, input.now)
        .map_err(|f| format!("the document history does not verify: {f}"))?;
    if let Some(wanted) = input.log_id
        && wanted != format!("{}{}", docvh::PREFIX, log.scid)
    {
        return Err(format!(
            "this history is not {wanted}. It is {}{}",
            docvh::PREFIX,
            log.scid
        ));
    }
    let named = docvh::identifiers_in(input.document);
    if !named.is_empty() && !named.contains(&log.scid) {
        warnings.push(Warning::new(
            "copy-names-another-history",
            "The copy names a different history from the one given.",
        ));
    }
    Ok(log)
}

/// Compares other copies of the history, as in VH Log "Comparing Copies".
fn apply_evidence(
    input: &CheckInput<'_>,
    log: &mut Log,
    warnings: &mut Vec<Warning>,
) -> Result<(), String> {
    for evidence in &input.evidence {
        let Evidence::OtherHistory(bytes) = evidence;
        let other = match vhlog::verify(bytes, input.history_witness, &DocVh, input.now) {
            Ok(other) if other.scid == log.scid => other,
            Ok(_) => {
                warnings.push(Warning::new(
                    "other-copy-ignored",
                    "Another copy given is a different history.",
                ));
                continue;
            }
            Err(failure) => {
                warnings.push(Warning::new(
                    "other-copy-ignored",
                    format!("Another copy given does not verify: {failure}"),
                ));
                continue;
            }
        };
        if let Some((a, b)) = log
            .entries
            .iter()
            .zip(&other.entries)
            .find(|(a, b)| a.version_id != b.version_id)
        {
            warnings.push(Warning::new(
                "history-forked",
                format!(
                    "Two copies of the history disagree from entry {}: {} and {}.",
                    a.number, a.version_id, b.version_id
                ),
            ));
            return Err(
                "the history was forked. Two copies verify but differ, so neither can be relied on"
                    .into(),
            );
        }
        if other.entries.len() > log.entries.len() {
            warnings.push(Warning::new(
                "newer-history-found",
                "Another copy of the history has more entries, so it was used.",
            ));
            *log = other;
        }
    }
    Ok(())
}

fn note_log_state(log: &Log, warnings: &mut Vec<Warning>) {
    if let Some(failure) = &log.failure {
        warnings.push(Warning::new(
            "history-has-invalid-entries",
            format!(
                "The history is broken from {failure}. Only the {} entries before it count.",
                log.entries.len()
            ),
        ));
    }
    if log.heartbeat_missed {
        warnings.push(Warning::new(
            "heartbeat-missed",
            "The history promised regular entries and stopped, so it counts as closed.",
        ));
    } else if log.deactivated {
        warnings.push(Warning::new(
            "history-closed",
            "The publisher closed this history.",
        ));
    }
}

/// The first entry fixes the publisher. A later one cannot name another DID.
fn link_entry(
    entry: &Entry,
    log: &Log,
    histories: &[Result<DidHistory, String>],
    by_list: Option<&ByList>,
    policies: &Policies,
) -> EntryLink {
    let Some(publisher) = policies.naming.publisher(&entry.active_state) else {
        return EntryLink {
            did: None,
            listing: Listing::CannotTell("the version record names no DID".into()),
        };
    };
    let listing = match policies.naming.publisher(&log.entries[0].active_state) {
        Some(started) if started.did != publisher.did => Listing::NotListed(format!(
            "the first entry of the history names {}, and that cannot change",
            started.did
        )),
        _ => match (by_list, select(histories, &publisher.did)) {
            (Some(by_list), Ok(history)) => {
                let cited = publisher.version_id.as_deref();
                match history.in_use(&publisher.did, entry.version_time, cited) {
                    Listing::Listed => {
                        by_list
                            .registration
                            .lookup(log, entry.number, entry.version_time)
                    }
                    other => other,
                }
            }
            _ => lookup_all(&publisher, entry, histories),
        },
    };
    // Its identifier holds a hash, so nobody could cite it before it existed.
    let listing = match listing {
        Listing::Listed if entry.number == 1 && publisher.version_id.is_none() => {
            Listing::CannotTell(format!(
                "the first entry of the history does not cite a version of {}, so nothing shows that the DID came first",
                publisher.did
            ))
        }
        other => other,
    };
    EntryLink {
        did: Some(publisher.did),
        listing,
    }
}

/// When an entry cannot be checked because the DID history given stops before
/// it, the time that DID history ends.
fn did_history_too_short(
    log: &Log,
    links: &[EntryLink],
    histories: &[Result<DidHistory, String>],
) -> Option<Time> {
    log.entries.iter().zip(links).find_map(|(entry, link)| {
        if !matches!(link.listing, Listing::CannotTell(_)) {
            return None;
        }
        let ends = select(histories, link.did.as_ref()?).ok()?.last_time();
        (entry.version_time > ends).then_some(ends)
    })
}

fn select<'a>(
    histories: &'a [Result<DidHistory, String>],
    did: &str,
) -> Result<&'a DidHistory, String> {
    DidHistory::select(histories.iter().filter_map(|h| h.as_ref().ok()), did)
}

/// Every key that signed the entry must be listed: on the entry's own date, and
/// in the DID version it cites, if it cites one.
fn lookup_all(
    publisher: &Publisher,
    entry: &Entry,
    histories: &[Result<DidHistory, String>],
) -> Listing {
    let did = publisher.did.as_str();
    let history = match select(histories, did) {
        Ok(history) => history,
        Err(why) => return Listing::CannotTell(why),
    };
    entry
        .signers
        .iter()
        .flat_map(|key| {
            let by_date = history.lookup(did, entry.version_time, key);
            let cited = publisher.version_id.as_ref();
            [
                Some(by_date),
                cited.map(|id| history.lookup_version(id, key)),
            ]
        })
        .flatten()
        .find(|listing| *listing != Listing::Listed)
        .unwrap_or(Listing::Listed)
}

fn identify(
    input: &CheckInput<'_>,
    log: &Log,
    copy: Option<&CopyInfo>,
    warnings: &mut Vec<Warning>,
) -> Finding {
    if let Some(copy) = copy {
        return Finding::yes(format!(
            "the bytes match the file recorded for version {} in history entry {}",
            copy.version, copy.log_entry
        ));
    }
    if input.media_type.starts_with("text/") && input.document.windows(2).any(|w| w == b"\r\n") {
        let unix = replace_crlf(input.document);
        let hash = keys::multihash(&unix);
        if log.entries.iter().any(|e| {
            e.state
                .as_ref()
                .is_some_and(|s| docvh::file_hashes(s).contains(&hash.as_str()))
        }) {
            warnings.push(Warning::new(
                "line-endings",
                "With Windows line endings (CRLF) changed to LF, this file would match a recorded version.",
            ));
        }
    }
    if let Some(failure) = &log.failure {
        return Finding::cant_tell(format!(
            "no match in the entries that verify, and the history is broken from {failure}"
        ));
    }
    if log.unread > 0 {
        return Finding::cant_tell(
            "no match in the entries that count, and later entries in the file do not count",
        );
    }
    Finding::no(
        "no file in this history has exactly these bytes. Any difference counts, including line endings. This alone does not show tampering, and the copy could be newer than this saved history",
    )
}

fn replace_crlf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, b) in bytes.iter().enumerate() {
        if !(*b == b'\r' && bytes.get(i + 1) == Some(&b'\n')) {
            out.push(*b);
        }
    }
    out
}

fn which_version(
    input: &CheckInput<'_>,
    log: &Log,
    copy: Option<&CopyInfo>,
    register: &Register,
) -> Finding {
    let Some(copy) = copy else {
        return Finding::cant_tell("the copy is not a recorded version");
    };
    let mine = &copy.version;
    match &input.want {
        Want::Version(wanted) if wanted == mine => {
            Finding::yes(format!("this is version {mine}, as asked"))
        }
        Want::Version(wanted) => {
            Finding::no(format!("this is version {mine}, not version {wanted}"))
        }
        Want::Latest => match register.latest() {
            Some(latest) if latest.version != *mine => Finding::no(format!(
                "this is version {mine}. The history records a later version, {}",
                latest.version
            )),
            _ => Finding::cant_tell(format!(
                "this is version {mine}, and the saved history shows nothing later. Saved files cannot show that there is nothing newer"
            )),
        },
        Want::AppliedOn(date) => {
            let day = time::format(*date);
            let then = Register::build(log.entries.iter().filter(|e| e.version_time <= *date));
            let complete = log.entries.last().is_some_and(|e| e.version_time > *date);
            match then.latest() {
                Some(applied) if applied.version == *mine && copy.recorded_at > day => {
                    Finding::cant_tell(format!(
                        "version {mine} was the latest on {day}, but these exact bytes were recorded later, on {}",
                        copy.recorded_at
                    ))
                }
                Some(applied) if applied.version == *mine && complete => Finding::yes(format!(
                    "version {mine} was the latest version on {day}, by the history's own dates"
                )),
                Some(applied) if applied.version == *mine => Finding::cant_tell(format!(
                    "the saved history ends before or on {day}. It shows version {mine}, but a newer entry could exist"
                )),
                Some(applied) => Finding::no(format!(
                    "this is version {mine}. On {day} the latest version was {} or newer",
                    applied.version
                )),
                None if complete => Finding::no(format!("no version had been published by {day}")),
                None => Finding::cant_tell(format!("nothing is known about {day}")),
            }
        }
    }
}

fn publisher(
    input: &CheckInput<'_>,
    links: &[EntryLink],
    recorded: Option<(usize, &Entry)>,
    histories: &[Result<DidHistory, String>],
    has_list: bool,
    policies: &Policies,
    warnings: &mut Vec<Warning>,
) -> (Finding, Option<String>) {
    let Some((index, entry)) = recorded else {
        return (
            Finding::cant_tell("the copy is not a recorded version, so it has no known publisher"),
            None,
        );
    };
    // With a list, the document's keys need not be in the DID.
    let first_entry = if has_list {
        None
    } else {
        first_key_listed_before_history(&links[0].listing)
    };
    if let Some((Answer::No, why)) = &first_entry {
        return (Finding::no(why.clone()), None);
    }
    let link = &links[index];
    let Some(did) = &link.did else {
        return (Finding::cant_tell("the version record names no DID"), None);
    };
    match &link.listing {
        Listing::NotListed(why) => {
            return (
                Finding::no(format!("the record names {did}, but {why}")),
                None,
            );
        }
        Listing::CannotTell(why) => {
            return (
                Finding::cant_tell(format!("the record names {did}, but {why}")),
                None,
            );
        }
        Listing::Listed => {}
    }

    if let Some((answer, why)) = first_entry {
        return (Finding::new(answer, why), None);
    }
    // Open question 3.
    let history = match select(histories, did) {
        Ok(history) => history,
        Err(why) => return (Finding::cant_tell(why), None),
    };
    let signing = Signing {
        claimed_time: entry.version_time,
        key_listed_now: entry.signers.iter().all(|k| history.lists_now(k)),
        did_history_ends: history.last_time(),
        evidence: &input.evidence,
    };
    if has_list {
        // The DID still comes first.
        let refused = match &links[0].listing {
            Listing::Listed => None,
            Listing::NotListed(why) => Some((Answer::No, why)),
            Listing::CannotTell(why) => Some((Answer::CantTell, why)),
        };
        if let Some((answer, why)) = refused {
            let why = format!("the record names {did}, but {why}");
            return (Finding::new(answer, why), None);
        }
        warnings.push(signing_time_warning());
        return (
            Finding::yes(format!(
                "{did} is named in the record, and its list names this document. When it was signed cannot be confirmed"
            )),
            Some(did.clone()),
        );
    }
    let assessment = policies.backdating.assess(&signing);
    warnings.extend(assessment.warnings);
    match assessment.downgrade {
        Some((answer, why)) => (Finding::new(answer, why), None),
        None => (
            Finding::yes(format!(
                "{did} is named in the record, and it listed the signing key on the date of the entry. When it was signed cannot be confirmed"
            )),
            Some(did.clone()),
        ),
    }
}

fn describe(entry: &Entry, link: &EntryLink, earlier: &[Entry]) -> Change {
    let mut what = Vec::new();
    if let Some(record) = &entry.state {
        let version = record["version"].as_str().unwrap_or_default();
        let status = record["status"].as_str().unwrap_or_default();
        let before = earlier
            .iter()
            .rev()
            .filter_map(|e| e.state.as_ref())
            .find(|r| r["version"].as_str() == Some(version));
        match before {
            None => what.push(format!("version {version} added with status {status}")),
            Some(before) => {
                if before["status"].as_str() != Some(status) {
                    what.push(format!("version {version} is now {status}"));
                }
            }
        }
        let old: Vec<&str> = before.map(docvh::file_hashes).unwrap_or_default();
        let added = docvh::file_hashes(record)
            .into_iter()
            .filter(|h| !old.contains(h))
            .count();
        if added > 0 {
            what.push(format!("{added} file(s) recorded"));
        }
    }
    let parameters = &entry.parameters;
    if entry.number > 1 && parameters.get("nextKeyHashes").is_some() {
        what.push("next signing key changed".into());
    }
    if parameters.get("witness").is_some() {
        what.push("witnesses changed".into());
    }
    if parameters.get("deactivated") == Some(&Value::Bool(true)) {
        what.push("history closed".into());
    }
    if what.is_empty() {
        what.push("no change to the versions".into());
    }
    Change {
        log_entry: entry.number,
        time: time::format(entry.version_time),
        what: what.join("; "),
        did: link.did.clone(),
        did_listed_key: match link.listing {
            Listing::Listed => Answer::Yes,
            Listing::NotListed(_) => Answer::No,
            Listing::CannotTell(_) => Answer::CantTell,
        },
        signing_keys: entry.signers.iter().map(|k| k.multikey.clone()).collect(),
    }
}

fn all_changes(log: &Log, links: &[EntryLink], has_list: bool) -> Finding {
    let entry_with = |wanted: fn(&Listing) -> bool| {
        links
            .iter()
            .position(|l| wanted(&l.listing))
            .map(|i| (i + 1, &links[i].listing))
    };
    if let Some((number, Listing::NotListed(why))) =
        entry_with(|l| matches!(l, Listing::NotListed(_)))
    {
        return Finding::no(format!(
            "entry {number} is not shown to be from its DID: {why}"
        ));
    }
    if let Some(failure) = &log.failure {
        return Finding::cant_tell(format!(
            "the history is broken from {failure}, so changes from there on are unknown"
        ));
    }
    if log.unread > 0 {
        return Finding::cant_tell(
            "the file holds entries made after a missed heartbeat. They do not count",
        );
    }
    if let Some((number, Listing::CannotTell(why))) =
        entry_with(|l| matches!(l, Listing::CannotTell(_)))
    {
        return Finding::cant_tell(format!("entry {number}: {why}"));
    }
    let why = if has_list {
        "the DID's list names this document"
    } else {
        "each signing key was listed by the DID named"
    };
    Finding::yes(format!(
        "all {} entries in the saved history verify, and {why}. When they were signed cannot be confirmed",
        links.len()
    ))
}

fn saved_files(
    log: &Log,
    links: &[EntryLink],
    histories: &[Result<DidHistory, String>],
    by_list: Option<&ByList>,
) -> Finding {
    if let Some(why) = links
        .iter()
        .filter_map(|l| l.did.as_ref())
        .find_map(|did| select(histories, did).err())
    {
        return Finding::no(why);
    }
    if links.iter().any(|l| l.did.is_none()) {
        return Finding::no("an entry names no DID, so there is nothing to check it against");
    }
    if let Some(Err(why)) = by_list.map(|b| &b.list) {
        return Finding::no(why.clone());
    }
    if let Some(failure) = &log.failure {
        return Finding::cant_tell(format!("the document history is broken from {failure}"));
    }
    if let Some(problem) = by_list.and_then(|b| b.list.as_ref().ok()?.problem()) {
        return Finding::cant_tell(problem);
    }
    if histories
        .iter()
        .any(|h| h.as_ref().map_or(true, |h| h.problem.is_some()))
    {
        return Finding::cant_tell("part of a DID history does not verify");
    }
    if by_list.is_none()
        && let Some(ends) = did_history_too_short(log, links, histories)
    {
        return Finding::cant_tell(format!(
            "the saved DID history ends on {}, too early to check every entry",
            time::format(ends)
        ));
    }
    Finding::yes(
        "every check used only the saved files. No website or current key was needed. This does not cover whether anything newer exists",
    )
}
