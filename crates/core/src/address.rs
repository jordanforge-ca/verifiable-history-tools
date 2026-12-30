//! The check at the address the publisher's DID gives, with optional approvers.
//!
//! Saved files alone cannot expose a stolen signing key (open question 3).
//! This check does not believe them on their own:
//!
//! 1. The document's text names its DID and its history.
//! 2. The DID gives the address. An address that came with a copy is not used,
//!    unless it is part of the DID's own address.
//! 3. The DID history and the document history come from that address.
//! 4. If the address was not reached, or does not hold this exact file, the
//!    publisher is not confirmed.
//!
//! That is fooled when a thief controls the website **and** a document signing
//! key. So a DID may also name approvers for its documents. Then enough of them
//! must have approved this version. Their signatures can be saved with a copy,
//! so with approvers the address need not be reached.
//!
//! A DID may name a signed list of its documents instead of their keys. If that
//! list records this version, that confirms it too, without the address.
//!
//! A `did:vh` DID gives no address. Its files are the same wherever they come
//! from, so only approvers or a list can confirm a document.
//!
//! This library opens no connections, so the caller does the fetching.

use didwebvh_rs::{host_policy::HostPolicy, url::WebVHURL};
use serde::Serialize;

use crate::check::{CheckInput, Evidence, Want, check};
use crate::did_history::DidHistory;
use crate::didvh;
use crate::docvh::{self, DocVh};
use crate::keys;
use crate::policy::Policies;
use crate::report::{Answer, ApprovalCount, ConfirmedBy, Finding, Report, Warning};
use crate::time::Time;
use crate::vhlog::{self, Approvals, Log, WitnessRule};

/// How the document's text names its DID. Provisional: see open question 1.
const PUBLISHED_BY: &str = "Published by: ";
/// How it says where its history is. Optional, and provisional too.
const HISTORY_ADDRESS: &str = "History address: ";

/// History files, from the publisher's address or saved with a copy.
#[derive(Default)]
pub struct HistoryFiles<'a> {
    /// The DID history. More than one only among saved files.
    pub did_histories: Vec<&'a [u8]>,
    pub did_witnesses: Vec<&'a [u8]>,
    /// Document histories, each with its approvals if it has any. Histories of
    /// other documents may be among them.
    pub histories: Vec<(&'a [u8], Option<&'a [u8]>)>,
}

pub struct AddressInput<'a> {
    pub document: &'a [u8],
    pub media_type: &'a str,
    /// The DID the reader expects. Then the document's text need not name one,
    /// so the file can be of any type.
    pub expected_did: Option<&'a str>,
    /// What the publisher's address returned, just now. `None` when it was not
    /// reached.
    pub at_address: Option<HistoryFiles<'a>>,
    /// Files the reader already has. The DID history can show that the one at
    /// the address is out of date. The rest count only with enough approvals.
    pub held: Option<HistoryFiles<'a>>,
    pub now: Time,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddressReport {
    pub experimental: bool,
    /// Is it confirmed that the DID published this file? "Can't tell" means
    /// not confirmed.
    pub publisher: Finding,
    /// Is it the newest version?
    pub newest: Finding,
    /// What confirmed the publisher. Empty unless `publisher` is "yes".
    pub confirmed_by: Vec<ConfirmedBy>,
    /// Set when the DID names approvers for its documents.
    pub approvals: Option<ApprovalCount>,
    /// The DID the document names.
    pub named_did: Option<String>,
    /// Where that DID's history is published. A `did:vh` DID doesn't say.
    pub did_history_url: Option<String>,
    /// Where the document says its own history is, if it says so.
    pub document_history_url: Option<String>,
    /// Set only when `publisher` is "yes".
    pub copy_version: Option<String>,
    pub warnings: Vec<Warning>,
}

/// The one value given by lines that start with `label`.
fn one_line<'a>(document: &'a [u8], label: &str) -> Result<Option<&'a str>, String> {
    let text = std::str::from_utf8(document).map_err(|_| "the document is not text")?;
    let mut found: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix(label))
        .map(str::trim)
        .collect();
    found.sort_unstable();
    found.dedup();
    match found[..] {
        [] => Ok(None),
        [one] => Ok(Some(one)),
        _ => Err(format!(
            "the document has more than one \"{}\"",
            label.trim_end_matches(": ")
        )),
    }
}

/// The DID to check against: the one the reader expects, or else the one the
/// document's own text names. If both are there, they must agree.
fn the_did(input: &AddressInput<'_>) -> Result<String, String> {
    let Some(expected) = input.expected_did else {
        return named_did(input.document);
    };
    let is_text = std::str::from_utf8(input.document).is_ok();
    if is_text && one_line(input.document, PUBLISHED_BY)?.is_some() {
        let named = named_did(input.document)?;
        if named != expected {
            return Err(format!(
                "the document names {named}, not {expected}, the DID you expect"
            ));
        }
    }
    Ok(expected.to_string())
}

/// The one DID named by the document's own text.
pub fn named_did(document: &[u8]) -> Result<String, String> {
    match one_line(document, PUBLISHED_BY)? {
        Some(did) if did.starts_with("did:webvh:") || did.starts_with(didvh::PREFIX) => {
            Ok(did.to_string())
        }
        Some(other) => Err(format!(
            "the document names {other}, not a did:webvh or did:vh DID"
        )),
        None => Err("the document does not name its DID".into()),
    }
}

/// Where a `did:webvh` DID publishes its history. Private hosts are refused.
pub fn did_history_url(did: &str) -> Result<String, String> {
    WebVHURL::parse_did_url(did)
        .and_then(|url| url.get_fetch_url("did.jsonl", HostPolicy::default()))
        .map(|url| url.to_string())
        .map_err(|e| format!("the DID gives no usable address: {e}"))
}

/// Where the document says its history is. It must be at or below the address
/// the DID gives, so that a false copy cannot send the reader somewhere else.
pub fn document_history_url(document: &[u8], did: &str) -> Result<Option<String>, String> {
    let Some(url) = one_line(document, HISTORY_ADDRESS)? else {
        return Ok(None);
    };
    let did_url = did_history_url(did)?;
    let base = did_url
        .strip_suffix(".well-known/did.jsonl")
        .or_else(|| did_url.strip_suffix("did.jsonl"))
        .unwrap_or(&did_url);
    let plain = |path: &str| {
        path.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~/".contains(&b))
            && !path.split('/').any(|part| matches!(part, "" | "." | ".."))
    };
    match url.strip_prefix(base) {
        Some(path) if plain(path) => Ok(Some(url.to_string())),
        _ => Err(format!(
            "the document says its history is at {url}, which is not under its DID's own address, {base}"
        )),
    }
}

pub fn check_at_address(input: &AddressInput<'_>, policies: &Policies) -> AddressReport {
    let mut report = AddressReport {
        experimental: true,
        publisher: Finding::cant_tell(""),
        newest: Finding::cant_tell("the publisher is not confirmed"),
        confirmed_by: Vec::new(),
        approvals: None,
        named_did: None,
        did_history_url: None,
        document_history_url: None,
        copy_version: None,
        warnings: Vec::new(),
    };
    if let Err(why) = fill(input, policies, &mut report) {
        report.publisher = Finding::cant_tell(format!("not confirmed: {why}"));
    }
    report
}

/// Fills in the report, or says why the publisher is not confirmed.
fn fill(
    input: &AddressInput<'_>,
    policies: &Policies,
    report: &mut AddressReport,
) -> Result<(), String> {
    let did = the_did(input)?;
    report.named_did = Some(did.clone());
    // A did:vh DID has no address of its own to hold the document's against.
    if !did.starts_with(didvh::PREFIX) {
        report.did_history_url = Some(did_history_url(&did)?);
        if std::str::from_utf8(input.document).is_ok() {
            report.document_history_url = document_history_url(input.document, &did)?;
        }
    }

    let reader = Reader::new(input, policies, &did);
    let rule = reader.approvers()?;
    let at_address = reader.at_address();
    let approved = match &rule {
        Some(rule) => {
            let (given, approved) = reader.approved(rule);
            report.approvals = Some(ApprovalCount {
                needed: rule.threshold,
                given,
            });
            approved
        }
        None => None,
    };

    let found = match (at_address, &rule, approved) {
        // The DID names no approvers: the address decides, or its list does.
        (Ok(found), None, _) if found.answer() == Answer::Yes => {
            report.confirmed_by.push(ConfirmedBy::Address);
            if found.0.recorded_by_list {
                report.confirmed_by.push(ConfirmedBy::List);
            }
            found
        }
        (at_address, None, _) => match reader.recorded_by_list() {
            Some(found) => {
                report.confirmed_by.push(ConfirmedBy::List);
                not_shown_newest(found)
            }
            None => at_address?,
        },
        // Approved, and at the address too: the address says what is newest.
        (Ok(found), Some(_), Some(_)) if found.answer() == Answer::Yes => {
            report.confirmed_by = vec![ConfirmedBy::Address, ConfirmedBy::Approvers];
            found
        }
        (_, Some(_), Some(found)) => {
            report.confirmed_by.push(ConfirmedBy::Approvers);
            not_shown_newest(found)
        }
        // Not enough approvals. A "no" from the address still stands.
        (Ok(found), Some(_), None) if found.answer() == Answer::No => found,
        (_, Some(rule), None) => {
            let given = report.approvals.map_or(0, |a| a.given);
            return Err(format!(
                "the DID says its documents need approval from {} approver(s), and this file has {given}",
                rule.threshold
            ));
        }
    };

    report.warnings = found.0.warnings;
    if found.0.questions.publisher.answer == Answer::No {
        report.publisher = found.0.questions.publisher;
        return Ok(());
    }
    let listed = found.0.document_list.is_some();
    report.publisher = Finding::yes(match report.confirmed_by[..] {
        [ConfirmedBy::List] | [ConfirmedBy::Address, ConfirmedBy::List] => format!(
            "the list that {did} names records this version. This does not cover a thief who has the list's keys"
        ),
        [ConfirmedBy::Address] if listed => format!(
            "the address of {did} holds this file, and its list names this document. This does not cover a thief who controls that website and a document signing key"
        ),
        [ConfirmedBy::Address] => format!(
            "the address of {did} holds this file, and the DID listed the signing key. This does not cover a thief who controls that website and a signing key"
        ),
        _ => format!(
            "enough of the approvers that {did} names approved this file, and the DID listed the signing key. This does not cover a thief who has a signing key and enough approvers' keys"
        ),
    });
    // At the address, "can't tell" means the history shows nothing later.
    report.newest = match found.0.questions.version {
        no if no.answer == Answer::No => no,
        _ if report.confirmed_by.contains(&ConfirmedBy::Address) => {
            Finding::yes("the publisher's address shows nothing later")
        }
        other => other,
    };
    report.copy_version = found.0.copy.map(|copy| copy.version);
    Ok(())
}

/// Confirmed without the address, so a "yes" to "newest" is not known.
fn not_shown_newest(mut found: Found) -> Found {
    if found.0.questions.version.answer != Answer::No {
        found.0.questions.version = Finding::cant_tell("no address given by the DID confirms that");
    }
    found
}

/// The checker's report on one history. The publisher is "yes" or "no".
struct Found(Report);

impl Found {
    fn answer(&self) -> Answer {
        self.0.questions.publisher.answer
    }
}

/// Everything the reader has to go on.
struct Reader<'a> {
    input: &'a AddressInput<'a>,
    policies: &'a Policies,
    did: &'a str,
    /// The SCIDs the document names.
    named: Vec<String>,
    hash: String,
    did_histories: Vec<&'a [u8]>,
    did_witnesses: Vec<&'a [u8]>,
}

impl<'a> Reader<'a> {
    fn new(input: &'a AddressInput<'a>, policies: &'a Policies, did: &'a str) -> Self {
        let sources = || input.at_address.iter().chain(&input.held);
        Reader {
            input,
            policies,
            did,
            named: docvh::identifiers_in(input.document),
            hash: keys::multihash(input.document),
            did_histories: sources().flat_map(|s| s.did_histories.clone()).collect(),
            did_witnesses: sources().flat_map(|s| s.did_witnesses.clone()).collect(),
        }
    }

    /// The approvers named in the newest version of the DID that we have. They
    /// do not count when it names a list: the list has its own.
    fn approvers(&self) -> Result<Option<WitnessRule>, String> {
        let histories: Vec<DidHistory> = self
            .did_histories
            .iter()
            .filter_map(|bytes| DidHistory::load(bytes, &self.did_witnesses, self.input.now).ok())
            .filter(|history| history.is_for(self.did))
            .collect();
        if histories.is_empty() {
            return Ok(None);
        }
        let history = DidHistory::select(&histories, self.did)?;
        match history.document_list() {
            Ok(None) => history.document_approvers(),
            _ => Ok(None),
        }
    }

    /// The history, if it is one the document names, and the entry that first
    /// recorded this exact file. A file that names no history, such as one that
    /// is not text, passes when the reader said which DID to expect.
    fn records_it(&self, history: &[u8], witness: Option<&[u8]>) -> Option<(Log, usize)> {
        let log = vhlog::verify(history, witness, &DocVh, self.input.now).ok()?;
        let index = log.entries.iter().position(|e| {
            e.state
                .as_ref()
                .is_some_and(|s| docvh::file_hashes(s).contains(&self.hash.as_str()))
        })?;
        let any = self.named.is_empty() && self.input.expected_did.is_some();
        (any || self.named.contains(&log.scid)).then_some((log, index))
    }

    /// Asks the checker about one history. Other copies of it at the address
    /// that disagree show a fork.
    fn check(&self, history: &[u8], history_witness: Option<&[u8]>) -> Result<Found, String> {
        let evidence = self
            .input
            .at_address
            .iter()
            .flat_map(|site| &site.histories)
            .filter(|(bytes, _)| *bytes != history)
            .filter(|(bytes, witness)| {
                vhlog::verify(bytes, *witness, &DocVh, self.input.now)
                    .is_ok_and(|log| self.named.contains(&log.scid))
            })
            .map(|(bytes, _)| Evidence::OtherHistory(bytes))
            .collect();
        let report = check(
            &CheckInput {
                document: self.input.document,
                media_type: self.input.media_type,
                history,
                history_witness,
                approvals: self.histories().filter_map(|(_, given)| *given).collect(),
                did_histories: self.did_histories.clone(),
                did_witnesses: self.did_witnesses.clone(),
                lists: self.histories().copied().collect(),
                want: Want::Latest,
                log_id: None,
                expected_did: self.input.expected_did,
                now: self.input.now,
                evidence,
            },
            self.policies,
        );
        match report.questions.publisher.answer {
            Answer::CantTell => Err(report.questions.publisher.reason),
            Answer::Yes if report.publisher_did.as_deref() != Some(self.did) => {
                Err("the document and its history name different DIDs".into())
            }
            _ => Ok(Found(report)),
        }
    }

    /// What the publisher's address says.
    fn at_address(&self) -> Result<Found, String> {
        if self.did.starts_with(didvh::PREFIX) {
            return Err("a did:vh DID gives no address, so only its approvers or its list can confirm a document".into());
        }
        let site = self
            .input
            .at_address
            .as_ref()
            .ok_or("the publisher's address was not reached")?;
        let did_history = site
            .did_histories
            .first()
            .ok_or("the publisher's address does not hold a DID history")?;
        if !DidHistory::load(did_history, &self.did_witnesses, self.input.now)
            .map_err(|why| format!("at the publisher's address, {why}"))?
            .is_for(self.did)
        {
            return Err(format!(
                "the address does not hold the history of {}",
                self.did
            ));
        }
        let (history, witness) = site
            .histories
            .iter()
            .find(|(bytes, witness)| self.records_it(bytes, *witness).is_some())
            .ok_or(
                "the publisher's address does not hold this exact file in the history it names",
            )?;
        self.check(history, *witness)
    }

    /// Every history file, from the address or saved. The DID's list may be
    /// among them.
    fn histories(&self) -> impl Iterator<Item = &(&'a [u8], Option<&'a [u8]>)> {
        let sources = self.input.at_address.iter().chain(&self.input.held);
        sources.flat_map(|s| &s.histories)
    }

    /// The checker's report on a copy whose version the DID's list records.
    fn recorded_by_list(&self) -> Option<Found> {
        self.histories()
            .filter(|(history, witness)| self.records_it(history, *witness).is_some())
            .filter_map(|(history, witness)| self.check(history, *witness).ok())
            .find(|found| found.0.recorded_by_list)
    }

    /// The most approvals any history gives this file, and the checker's report
    /// on that history if they are enough.
    fn approved(&self, rule: &WitnessRule) -> (u64, Option<Found>) {
        let files: Vec<&[u8]> = self
            .histories()
            .filter_map(|(_, approvals)| *approvals)
            .collect();
        let mut most = 0;
        for (history, witness) in self.histories() {
            let Some((log, index)) = self.records_it(history, *witness) else {
                continue;
            };
            let approvals = Approvals::read(&log.entries, &files);
            let given = rule.approvals(&log.entries, index, &approvals);
            most = most.max(given);
            if given >= rule.threshold
                && let Ok(found) = self.check(history, *witness)
                && found.answer() == Answer::Yes
            {
                return (given, Some(found));
            }
        }
        (most, None)
    }
}

/// The full check, for a reader who wants more than signing keys: the publisher
/// is a "yes" only if its address, approvers or list confirms this version.
/// `at_address` is what the publisher's address returned, if it was reached.
pub fn check_and_confirm(
    input: &CheckInput<'_>,
    at_address: Option<HistoryFiles<'_>>,
    policies: &Policies,
) -> Report {
    let mut report = check(input, policies);
    let held = HistoryFiles {
        did_histories: input.did_histories.clone(),
        did_witnesses: input.did_witnesses.clone(),
        histories: std::iter::once((input.history, input.history_witness))
            .chain(input.lists.iter().copied())
            .collect(),
    };
    let confirmed = check_at_address(
        &AddressInput {
            document: input.document,
            media_type: input.media_type,
            expected_did: input.expected_did,
            at_address,
            held: Some(held),
            now: input.now,
        },
        policies,
    );
    report.publisher_did = (confirmed.publisher.answer == Answer::Yes)
        .then_some(confirmed.named_did)
        .flatten();
    report.questions.publisher = confirmed.publisher;
    report.confirmed_by = confirmed.confirmed_by;
    if matches!(input.want, Want::Latest) && confirmed.newest.answer != Answer::CantTell {
        report.questions.version = confirmed.newest;
    }
    for warning in confirmed.warnings {
        if !report.warnings.iter().any(|w| w.code == warning.code) {
            report.warnings.push(warning);
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_document_must_name_exactly_one_did() {
        let named = |text: &str| named_did(text.as_bytes());
        assert_eq!(
            named("# A\n\nPublished by: did:webvh:Qm:a.example\n"),
            Ok("did:webvh:Qm:a.example".into())
        );
        assert!(named("# A\n").is_err());
        assert!(named("Published by: did:web:a.example\n").is_err());
        assert_eq!(named("Published by: did:vh:Qm\n"), Ok("did:vh:Qm".into()));
        assert!(
            named("Published by: did:webvh:Qm:a.example\nPublished by: did:webvh:Qm:b.example\n")
                .is_err()
        );
        // Naming the same DID twice is still one DID.
        let twice = "Published by: did:webvh:Qm:a.example\n".repeat(2);
        assert!(named(&twice).is_ok());
    }

    #[test]
    fn the_did_gives_the_address() {
        let scid = "QmXKWCYw3vjGRXWDVSwbGDkBvZ1Vo7VTBkMUKEsYxEHGaQ";
        let url = |rest: &str| did_history_url(&format!("did:webvh:{scid}:{rest}"));
        assert_eq!(
            url("a.example").unwrap(),
            "https://a.example/.well-known/did.jsonl"
        );
        assert_eq!(
            url("a.example:programs:grants").unwrap(),
            "https://a.example/programs/grants/did.jsonl"
        );
        assert!(url("localhost").is_err());
        assert!(url("127.0.0.1").is_err());
    }

    #[test]
    fn the_history_address_must_be_under_the_dids_own() {
        let scid = "QmXKWCYw3vjGRXWDVSwbGDkBvZ1Vo7VTBkMUKEsYxEHGaQ";
        let ask = |rest: &str, url: &str| {
            let text = format!("History address: {url}\n");
            document_history_url(text.as_bytes(), &format!("did:webvh:{scid}:{rest}"))
        };
        let good = "https://a.example/notices/widget/doc.jsonl";
        assert_eq!(ask("a.example", good), Ok(Some(good.into())));
        assert_eq!(ask("a.example:notices", good), Ok(Some(good.into())));
        for (rest, bad) in [
            ("a.example", "https://b.example/doc.jsonl"),
            ("a.example", "http://a.example/doc.jsonl"),
            ("a.example", "https://a.example.b.example/doc.jsonl"),
            ("a.example", "https://a.example@b.example/doc.jsonl"),
            ("a.example", "https://a.example/"),
            ("a.example:notices", "https://a.example/other/doc.jsonl"),
            (
                "a.example:notices",
                "https://a.example/notices/../doc.jsonl",
            ),
            (
                "a.example:notices",
                "https://a.example/notices/%2e%2e/doc.jsonl",
            ),
        ] {
            assert!(ask(rest, bad).is_err(), "{bad}");
        }
        assert_eq!(
            document_history_url(b"# A\n", "did:webvh:x:a.example"),
            Ok(None)
        );
    }
}
