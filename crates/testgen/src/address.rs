//! Writes `address-cases/`: the check at the publisher's own address.
//!
//! `address/` holds what the address returned. `carried/` holds files that
//! came with a copy. The check ignores those, except a DID history.

use serde_json::{Map, Value, json};

use crate::sign::{Did, Key, Log, Style, Version};
use crate::{Case, NOW, PUBLISHER, draft, record};

const THEFT: &str = "2026-11-20T09:00:00Z";
const ADVICE: &str = "This widget is safe in water.";

fn text(did: &str, scid: &str, version: &str, advice: &str) -> String {
    format!(
        "# Widget Safety Notice\n\nVersion {version}\n\nPublished by: {did}\nDocument history: doc-vh:{scid}\n\n{advice}\n"
    )
}

/// A case with no files from the address. `right` holds the two right
/// answers: did the DID publish it, and is it the newest version?
fn case(
    name: &'static str,
    title: &'static str,
    description: &'static str,
    document: &str,
    right: [&str; 2],
) -> Case {
    let expected: Map<String, Value> = [("publisher", right[0]), ("newest", right[1])]
        .into_iter()
        .map(|(question, answer)| (question.to_string(), json!(answer)))
        .collect();
    Case {
        kind: "address",
        name,
        title,
        description,
        open: None,
        files: vec![("document.md", document.to_string())],
        inputs: json!({ "document": "document.md", "now": NOW }),
        expected,
        warnings: Vec::new(),
    }
}

impl Case {
    fn at_address(self, did: &str, history: &Log) -> Case {
        self.file("address/did.jsonl", did.to_string())
            .file("address/doc.jsonl", history.jsonl())
            .input("atAddress", "address")
    }

    /// Files that came with the copy.
    fn carried(self, did: &str, history: &Log) -> Case {
        self.file("carried/did.jsonl", did.to_string())
            .file("carried/doc.jsonl", history.jsonl())
            .input("heldDidHistories", json!(["carried/did.jsonl"]))
    }
}

/// A document history whose first entry is a draft, so that the text of
/// version 1.0 can hold the history's identifier.
async fn started(did: &str, dates: [&str; 2], keys: [&Key; 2], advice: &str) -> (Log, String) {
    let mut log = Log::start(dates[0], draft(did), &[keys[1]], json!({}), keys[0]).await;
    let document = text(did, &log.scid, "1.0", advice);
    log.append(
        dates[1],
        record(did, "1.0", "final", &document),
        json!({}),
        keys[1],
    )
    .await;
    (log, document)
}

pub async fn cases() -> Vec<Case> {
    const YES: &str = "yes";
    const NO: &str = "no";
    const NOT_CONFIRMED: &str = "cant_tell";

    let k = [0, 1, 2].map(|i| Key::ml_dsa(&format!("document key {i}")));
    let (old_key, key_in_use) = (&k[1], &k[2]);
    let controller = Key::ml_dsa("DID update key");
    let mut publisher = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &controller,
        &[&k[0], &k[1]],
        Style::Reference,
        None,
    )
    .await;
    // What the DID history said before the old key was removed.
    let old_did = publisher.jsonl();
    publisher
        .update("2025-06-01T09:00:00Z", &controller, &[&k[2]], None)
        .await;
    let (id, did) = (publisher.id.as_str(), publisher.jsonl());

    let first_dates = ["2025-01-10T09:00:00Z", "2025-01-15T09:00:00Z"];
    let (mut log, v1) = started(id, first_dates, [&k[0], &k[1]], "Check it before use.").await;
    log.append(
        "2025-03-10T09:00:00Z",
        record(id, "1.0", "superseded", &v1),
        json!({ "nextKeyHashes": [k[2].hash()] }),
        &k[1],
    )
    .await;
    let v2 = text(id, &log.scid, "2.0", "Do not use the widget near water.");
    log.append(
        "2025-06-10T09:00:00Z",
        record(id, "2.0", "final", &v2),
        json!({}),
        &k[2],
    )
    .await;

    // What a thief can make. None of it needs the DID's update key.
    let false_version = async |entries: usize, at: &str, version: &str, key: &Key| {
        let mut forged = log.first_entries(entries);
        let document = text(id, &log.scid, version, ADVICE);
        forged
            .append(at, record(id, version, "final", &document), json!({}), key)
            .await;
        (forged, document)
    };
    let (backdated, backdated_text) =
        false_version(2, "2025-02-20T09:00:00Z", "2.0", old_key).await;
    let (removed, removed_text) = false_version(2, THEFT, "2.0", old_key).await;
    let (in_use, in_use_text) = false_version(4, THEFT, "3.0", key_in_use).await;
    let false_dates = ["2025-02-20T09:00:00Z", "2025-02-21T09:00:00Z"];
    let (whole_new, whole_new_text) = started(id, false_dates, [&k[0], &k[1]], ADVICE).await;
    let own = ["thief key 0", "thief key 1"].map(Key::ml_dsa);
    let (no_key, no_key_text) = started(id, false_dates, [&own[0], &own[1]], ADVICE).await;

    // Two genuine documents whose text names no DID, or a different one.
    let mut unnamed = Log::start(first_dates[0], draft(id), &[&k[1]], json!({}), &k[0]).await;
    let mut misnamed = unnamed.clone();
    let full = text(id, &unnamed.scid, "1.0", "Check it before use.");
    let unnamed_text = full.replace(&format!("Published by: {id}\n"), "");

    // Another publisher, with its own DID.
    let other = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        "other.example",
        &own[0],
        &[&own[0], &own[1]],
        Style::Reference,
        None,
    )
    .await;

    let misnamed_text = full.replace(id, &other.id);
    for (log, document) in [
        (&mut unnamed, &unnamed_text),
        (&mut misnamed, &misnamed_text),
    ] {
        log.append(
            first_dates[1],
            record(id, "1.0", "final", document),
            json!({}),
            &k[1],
        )
        .await;
    }

    vec![
        case(
            "01-newest-version",
            "The newest version, and the address was reached",
            "The publisher's address holds this file and shows nothing later.",
            &v2,
            [YES, YES],
        )
        .at_address(&did, &log)
        .expect("copyVersion", "2.0"),
        case(
            "02-older-version",
            "An older version, and the address was reached",
            "The publisher did publish it, and its address shows a later version.",
            &v1,
            [YES, NO],
        )
        .at_address(&did, &log)
        .expect("copyVersion", "1.0"),
        case(
            "03-address-not-reached",
            "A genuine version, and the address was not reached",
            "The cost of this check: a genuine copy is not confirmed either, even with all its history files.",
            &v2,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .carried(&did, &log),
        case(
            "04-altered-copy",
            "A copy with one word changed",
            "The address does not hold this exact file.",
            &v2.replace("Do not use", "Do use"),
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&did, &log),
        case(
            "05-false-copy-without-a-key",
            "A false copy made without any of the publisher's keys",
            "The files with the copy are ignored. The address does not hold it.",
            &no_key_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&did, &log)
        .carried(&did, &no_key),
        case(
            "06-stolen-old-key-backdated-version",
            "A stolen old key adds a version with a false date",
            "Saved files alone give a wrong yes (test case 31). The address does not hold it.",
            &backdated_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&did, &log)
        .carried(&did, &backdated),
        case(
            "07-stolen-old-key-whole-new-document",
            "A stolen old key makes a whole new document",
            "Saved files alone give a wrong yes (test case 33). The address does not hold it.",
            &whole_new_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&did, &log)
        .carried(&did, &whole_new),
        case(
            "08-removed-key-hidden-by-old-did-history",
            "A removed key, hidden by an old copy of the DID history",
            "Saved files alone give a wrong yes (test case 34). The address does not hold it.",
            &removed_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&did, &log)
        .carried(&old_did, &removed),
        case(
            "09-stolen-key-in-use",
            "The key in use now is stolen and signs a false version",
            "No date is false and the DID still lists the key. The address does not hold it.",
            &in_use_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&did, &log)
        .carried(&did, &in_use),
        case(
            "10-stolen-key-address-not-reached",
            "A stolen old key adds a version, and the address was not reached",
            "Nothing is confirmed without the address.",
            &backdated_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .carried(&did, &backdated),
        case(
            "11-website-broken-into-without-a-key",
            "The website is broken into, but no signing key is taken",
            "The address holds the false file. The DID never listed the key that signed it.",
            &no_key_text,
            [NO, NOT_CONFIRMED],
        )
        .at_address(&did, &no_key),
        case(
            "12-old-did-history-at-address-reader-has-newer",
            "The website is broken into and serves an old DID history, but the reader has a newer one",
            "The reader's own copy shows that the key had been removed.",
            &removed_text,
            [NO, NOT_CONFIRMED],
        )
        .at_address(&old_did, &removed)
        .file("carried/did.jsonl", did.clone())
        .input("heldDidHistories", json!(["carried/did.jsonl"])),
        case(
            "13-document-names-no-did",
            "A genuine file whose text does not name its DID",
            "Without the DID there is no address to ask.",
            &unnamed_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&did, &unnamed),
        case(
            "14-address-holds-another-did",
            "The address holds the history of a different DID",
            "It is not the DID the document names, so nothing there counts, even with the right one in hand.",
            &v2,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&other.jsonl(), &log)
        .carried(&did, &log),
        case(
            "15-two-histories-disagree-at-address",
            "The address holds two copies of the history that disagree",
            "Both verify, so neither can be relied on.",
            &backdated_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&did, &log)
        .file("address/doc-2.jsonl", backdated.jsonl())
        .warns(&["history-forked"]),
        case(
            "16-document-and-history-name-different-dids",
            "The document's text names one DID and its history names another",
            "The history is genuine, but it is not from the DID the document names.",
            &misnamed_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&other.jsonl(), &misnamed)
        .carried(&did, &misnamed),
        case(
            "17-website-and-signing-key-taken",
            "The website is broken into and a signing key is taken",
            "Not solved. The false version is at the real address and signed with a real key.",
            &in_use_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&did, &in_use)
        .open("question 3"),
        case(
            "18-website-serves-old-files",
            "The website is broken into and serves old files, so an old version looks newest",
            "Not solved. The version is genuine, but nothing there shows that a later one exists.",
            &v1,
            [YES, NOT_CONFIRMED],
        )
        .at_address(&old_did, &log.first_entries(2))
        .open("question 3"),
    ]
}
