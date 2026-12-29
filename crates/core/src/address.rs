//! The base check: ask at the address the publisher's DID gives.
//!
//! Saved files alone cannot expose a stolen signing key (open question 3).
//! This check does not try to. It believes only what the publisher's own
//! address returned:
//!
//! 1. The document's text names its DID and its history.
//! 2. The DID gives the address. An address that came with a copy is not used.
//! 3. The DID history and the document history come from that address.
//! 4. If the address was not reached, or does not hold this exact file, the
//!    publisher is not confirmed.
//!
//! It is fooled when a thief controls the website **and** a document signing
//! key. This library opens no connections, so the caller does the fetching.

use didwebvh_rs::{host_policy::HostPolicy, url::WebVHURL};
use serde::Serialize;

use crate::check::{CheckInput, Evidence, Want, check};
use crate::did_history::DidHistory;
use crate::docvh::{self, DocVh};
use crate::keys;
use crate::policy::Policies;
use crate::report::{Answer, Finding, Warning};
use crate::time::Time;
use crate::vhlog;

/// How the document's text names its DID. Provisional: see open question 1.
const PUBLISHED_BY: &str = "Published by: ";

/// What the publisher's address returned, just now.
#[derive(Default)]
pub struct AtAddress<'a> {
    pub did_history: &'a [u8],
    pub did_witnesses: Vec<&'a [u8]>,
    /// The document histories found there, each with its witness proofs if it
    /// has any. Histories of other documents may be among them.
    pub histories: Vec<(&'a [u8], Option<&'a [u8]>)>,
}

pub struct AddressInput<'a> {
    pub document: &'a [u8],
    pub media_type: &'a str,
    /// `None` when the address was not reached.
    pub at_address: Option<AtAddress<'a>>,
    /// DID histories the reader already has. They can only show that the one
    /// at the address is out of date. They never stand in for it.
    pub held_did_histories: Vec<&'a [u8]>,
    pub now: Time,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddressReport {
    pub experimental: bool,
    /// Does the publisher's address confirm that the DID published this file?
    /// "Can't tell" means not confirmed.
    pub publisher: Finding,
    /// Is it the newest version at that address?
    pub newest: Finding,
    /// The DID the document names.
    pub named_did: Option<String>,
    /// Where that DID's history is published.
    pub did_history_url: Option<String>,
    /// Set only when `publisher` is "yes".
    pub copy_version: Option<String>,
    pub warnings: Vec<Warning>,
}

/// The one DID named by the document's own text.
pub fn named_did(document: &[u8]) -> Result<String, String> {
    let text = std::str::from_utf8(document).map_err(|_| "the document is not text")?;
    let mut found: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix(PUBLISHED_BY))
        .map(str::trim)
        .collect();
    found.sort_unstable();
    found.dedup();
    match found[..] {
        [did] if did.starts_with("did:webvh:") => Ok(did.to_string()),
        [other] => Err(format!("the document names {other}, not a did:webvh DID")),
        [] => Err("the document does not name its DID".into()),
        _ => Err("the document names more than one DID".into()),
    }
}

/// Where a `did:webvh` DID publishes its history. Private hosts are refused.
pub fn did_history_url(did: &str) -> Result<String, String> {
    WebVHURL::parse_did_url(did)
        .and_then(|url| url.get_fetch_url("did.jsonl", HostPolicy::default()))
        .map(|url| url.to_string())
        .map_err(|e| format!("the DID gives no usable address: {e}"))
}

pub fn check_at_address(input: &AddressInput<'_>, policies: &Policies) -> AddressReport {
    let mut report = AddressReport {
        experimental: true,
        publisher: Finding::cant_tell(""),
        newest: Finding::cant_tell("the publisher is not confirmed"),
        named_did: None,
        did_history_url: None,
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
    let did = named_did(input.document)?;
    report.named_did = Some(did.clone());
    report.did_history_url = Some(did_history_url(&did)?);

    let site = input
        .at_address
        .as_ref()
        .ok_or("the publisher's address was not reached")?;
    if !DidHistory::load(site.did_history, &site.did_witnesses)
        .map_err(|why| format!("at the publisher's address, {why}"))?
        .is_for(&did)
    {
        return Err(format!("the address does not hold the history of {did}"));
    }

    // Every history there that the document names and that records this file.
    let named = docvh::identifiers_in(input.document);
    let hash = keys::multihash(input.document);
    let verified = |bytes: &[u8], witness| vhlog::verify(bytes, witness, &DocVh, input.now).ok();
    let (scid, history, history_witness) = site
        .histories
        .iter()
        .find_map(|(bytes, witness)| {
            let log = verified(bytes, *witness)?;
            let records_it = log.entries.iter().any(|e| {
                e.state
                    .as_ref()
                    .is_some_and(|s| docvh::file_hashes(s).contains(&hash.as_str()))
            });
            (named.contains(&log.scid) && records_it).then_some((log.scid, *bytes, *witness))
        })
        .ok_or("the publisher's address does not hold this exact file in the history it names")?;
    // Two copies of one history that disagree show a fork.
    let evidence = site
        .histories
        .iter()
        .filter(|(b, w)| *b != history && verified(b, *w).is_some_and(|log| log.scid == scid))
        .map(|(b, _)| Evidence::OtherHistory(b))
        .collect();

    let mut did_histories = vec![site.did_history];
    did_histories.extend(&input.held_did_histories);
    let found = check(
        &CheckInput {
            document: input.document,
            media_type: input.media_type,
            history,
            history_witness,
            did_histories,
            did_witnesses: site.did_witnesses.clone(),
            want: Want::Latest,
            log_id: None,
            now: input.now,
            evidence,
        },
        policies,
    );
    report.warnings = found.warnings;

    let publisher = found.questions.publisher;
    match publisher.answer {
        Answer::No => {
            report.publisher = publisher;
            return Ok(());
        }
        Answer::CantTell => return Err(publisher.reason),
        Answer::Yes if found.publisher_did.as_ref() != Some(&did) => {
            return Err("the document and its history name different DIDs".into());
        }
        Answer::Yes => {}
    }
    report.publisher = Finding::yes(format!(
        "the address of {did} holds this file, and the DID listed the signing key. This does not cover a thief who controls that website and a signing key"
    ));
    // "Can't tell" there means the history shows nothing later.
    report.newest = match found.questions.version {
        Finding {
            answer: Answer::No,
            reason,
        } => Finding::no(reason),
        _ => Finding::yes("the publisher's address shows nothing later"),
    };
    report.copy_version = found.copy.map(|copy| copy.version);
    Ok(())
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
}
