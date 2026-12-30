//! Writes `address-cases/`: the check at the publisher's own address.
//!
//! `address/` holds what the address returned. `carried/` holds files that
//! came with a copy.

use serde_json::{Map, Value, json};

use crate::sign::{Did, Key, Log, Style, Version, jsonl};
use crate::{Case, NOW, PUBLISHER, draft, record};

const THEFT: &str = "2026-11-20T09:00:00Z";
const ADVICE: &str = "This widget is safe in water.";
const HISTORY_URL: &str = "https://publisher.example/notices/widget/doc.jsonl";
const FIRST_DATES: [&str; 2] = ["2025-01-10T09:00:00Z", "2025-01-15T09:00:00Z"];

const YES: &str = "yes";
const NO: &str = "no";
const NOT_CONFIRMED: &str = "cant_tell";

fn text(did: &str, scid: &str, version: &str, advice: &str) -> String {
    format!(
        "# Widget Safety Notice\n\nVersion {version}\n\nPublished by: {did}\nDocument history: [doc-vh:{scid}]({HISTORY_URL})\n\n{advice}\n"
    )
}

/// A case with no history files. `right` holds the two right answers: did the
/// DID publish it, and is it the newest version?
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
            .input("held", "carried")
    }
}

fn document_key(i: u8) -> Key {
    Key::ml_dsa(&format!("document key {i}"))
}

/// A document history whose first entry is a draft, so that the text of
/// version 1.0 can hold the history's identifier. `cites` is the publisher as
/// the first entry names it: the DID, with the version it cites. `change`
/// alters the text.
async fn started(
    cites: &str,
    dates: [&str; 2],
    keys: [&Key; 2],
    advice: &str,
    change: impl Fn(String) -> String,
) -> (Log, String) {
    let did = cites.split('?').next().expect("a DID");
    let mut log = Log::start(dates[0], draft(cites), &[keys[1]], json!({}), keys[0]).await;
    let document = change(text(did, &log.scid, "1.0", advice));
    log.append(
        dates[1],
        record(did, "1.0", "final", &document),
        json!({}),
        keys[1],
    )
    .await;
    (log, document)
}

async fn other_did(domain: &str, keys: &[&Key]) -> Did {
    Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        domain,
        &Key::ml_dsa("other DID update key"),
        keys,
        Style::Reference,
        None,
    )
    .await
}

/// A publisher: its DID, and one document in two versions. The old document
/// key is removed from the DID on 1 June 2025.
struct Publisher {
    id: String,
    /// The DID, with its first version cited.
    cites: String,
    did: String,
    log: Log,
    v1: String,
    v2: String,
}

impl Publisher {
    async fn new() -> Publisher {
        let k = [0, 1, 2].map(document_key);
        let controller = Key::ml_dsa("DID update key");
        let mut did = Did::create(
            "2025-01-05T09:00:00Z",
            Version::V1_1,
            PUBLISHER,
            &controller,
            &[&k[0], &k[1]],
            Style::Reference,
            None,
        )
        .await;
        let id = did.id.clone();
        let cites = did.cites(1);
        did.update("2025-06-01T09:00:00Z", &controller, &[&k[2]], None)
            .await;

        let advice = "Check it before use.";
        let (mut log, v1) = started(&cites, FIRST_DATES, [&k[0], &k[1]], advice, |t| t).await;
        log.append(
            "2025-03-10T09:00:00Z",
            record(&id, "1.0", "superseded", &v1),
            json!({ "nextKeyHashes": [k[2].hash()] }),
            &k[1],
        )
        .await;
        let v2 = text(&id, &log.scid, "2.0", "Do not use the widget near water.");
        log.append(
            "2025-06-10T09:00:00Z",
            record(&id, "2.0", "final", &v2),
            json!({}),
            &k[2],
        )
        .await;
        Publisher {
            id,
            cites,
            did: did.jsonl(),
            log,
            v1,
            v2,
        }
    }

    /// The same DID, if its second version had kept both keys.
    async fn did_with_both_keys(&self) -> Did {
        let controller = Key::ml_dsa("DID update key");
        let k = [0, 1].map(document_key);
        let mut did = Did::create(
            "2025-01-05T09:00:00Z",
            Version::V1_1,
            PUBLISHER,
            &controller,
            &[&k[0], &k[1]],
            Style::Reference,
            None,
        )
        .await;
        did.update("2025-06-01T09:00:00Z", &controller, &[&k[0], &k[1]], None)
            .await;
        did
    }

    /// The DID history as it was after `count` entries.
    fn did_after(&self, count: usize) -> String {
        let lines: Vec<String> = self.did.lines().take(count).map(str::to_string).collect();
        jsonl(&lines)
    }

    /// What a thief with a document key can make, on top of the first `entries`
    /// entries. It does not need the DID's update key.
    async fn false_version(
        &self,
        entries: usize,
        at: &str,
        version: &str,
        key: &Key,
    ) -> (Log, String) {
        let mut log = self.log.first_entries(entries);
        let document = text(&self.id, &log.scid, version, ADVICE);
        log.append(
            at,
            record(&self.id, version, "final", &document),
            json!({}),
            key,
        )
        .await;
        (log, document)
    }

    /// The same with the removed key and a date from before its removal.
    async fn backdated(&self) -> (Log, String) {
        self.false_version(2, "2025-02-20T09:00:00Z", "2.0", &document_key(1))
            .await
    }

    /// The same with the key in use now, and its true date.
    async fn with_key_in_use(&self) -> (Log, String) {
        self.false_version(4, THEFT, "3.0", &document_key(2)).await
    }
}

pub async fn cases() -> Vec<Case> {
    let mut cases = address_alone().await;
    cases.extend(links().await);
    cases
}

/// Files at the address, and files that only came with a copy.
async fn address_alone() -> Vec<Case> {
    let p = Publisher::new().await;
    // What the DID history said before the old key was removed.
    let old_did = p.did_after(1);
    let k = [0, 1].map(document_key);

    let (backdated, backdated_text) = p.backdated().await;
    let (removed, removed_text) = p.false_version(2, THEFT, "2.0", &k[1]).await;
    let (in_use, in_use_text) = p.with_key_in_use().await;
    let false_dates = ["2025-02-20T09:00:00Z", "2025-02-21T09:00:00Z"];
    let (whole_new, whole_new_text) =
        started(&p.cites, false_dates, [&k[0], &k[1]], ADVICE, |t| t).await;
    let own = ["thief key 0", "thief key 1"].map(Key::ml_dsa);
    let (no_key, no_key_text) =
        started(&p.cites, false_dates, [&own[0], &own[1]], ADVICE, |t| t).await;

    // Two genuine documents whose text names no DID, or a different one.
    let other = other_did("other.example", &[&own[0], &own[1]]).await;
    let advice = "Check it before use.";
    let named = format!("Published by: {}\n", p.id);
    let (unnamed, unnamed_text) = started(&p.cites, FIRST_DATES, [&k[0], &k[1]], advice, |t| {
        t.replace(&named, "")
    })
    .await;
    let (misnamed, misnamed_text) = started(&p.cites, FIRST_DATES, [&k[0], &k[1]], advice, |t| {
        t.replace(&p.id, &other.id)
            .replace("https://publisher.example/", "https://other.example/")
    })
    .await;

    vec![
        case(
            "01-newest-version",
            "The newest version, and the address was reached",
            "The publisher's address holds this file and shows nothing later.",
            &p.v2,
            [YES, YES],
        )
        .at_address(&p.did, &p.log)
        .expect("confirmedBy", "address")
        .expect("copyVersion", "2.0"),
        case(
            "02-older-version",
            "An older version, and the address was reached",
            "The publisher did publish it, and its address shows a later version.",
            &p.v1,
            [YES, NO],
        )
        .at_address(&p.did, &p.log)
        .expect("copyVersion", "1.0"),
        case(
            "03-address-not-reached",
            "A genuine version, and the address was not reached",
            "The cost of this check: a genuine copy is not confirmed either, even with all its history files.",
            &p.v2,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .carried(&p.did, &p.log),
        case(
            "04-altered-copy",
            "A copy with one word changed",
            "The address does not hold this exact file.",
            &p.v2.replace("Do not use", "Do use"),
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &p.log),
        case(
            "05-false-copy-without-a-key",
            "A false copy made without any of the publisher's keys",
            "The files with the copy do not count. The address does not hold it.",
            &no_key_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &p.log)
        .carried(&p.did, &no_key),
        case(
            "06-stolen-old-key-backdated-version",
            "A stolen old key adds a version with a false date",
            "Saved files alone give a wrong yes (test case 31). The address does not hold it.",
            &backdated_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &p.log)
        .carried(&p.did, &backdated),
        case(
            "07-stolen-old-key-whole-new-document",
            "A stolen old key makes a whole new document",
            "Saved files alone give a wrong yes (test case 33). The address does not hold it.",
            &whole_new_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &p.log)
        .carried(&p.did, &whole_new),
        case(
            "08-removed-key-hidden-by-old-did-history",
            "A removed key, hidden by an old copy of the DID history",
            "Saved files alone give a wrong yes (test case 34). The address does not hold it.",
            &removed_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &p.log)
        .carried(&old_did, &removed),
        case(
            "09-stolen-key-in-use",
            "The key in use now is stolen and signs a false version",
            "No date is false and the DID still lists the key. The address does not hold it.",
            &in_use_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &p.log)
        .carried(&p.did, &in_use),
        case(
            "10-stolen-key-address-not-reached",
            "A stolen old key adds a version, and the address was not reached",
            "Nothing is confirmed without the address.",
            &backdated_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .carried(&p.did, &backdated),
        case(
            "11-website-broken-into-without-a-key",
            "The website is broken into, but no signing key is taken",
            "The address holds the false file. The DID never listed the key that signed it.",
            &no_key_text,
            [NO, NOT_CONFIRMED],
        )
        .at_address(&p.did, &no_key),
        case(
            "12-old-did-history-at-address-reader-has-newer",
            "The website is broken into and serves an old DID history, but the reader has a newer one",
            "The reader's own copy shows that the key had been removed.",
            &removed_text,
            [NO, NOT_CONFIRMED],
        )
        .at_address(&old_did, &removed)
        .file("carried/did.jsonl", p.did.clone())
        .input("held", "carried"),
        case(
            "13-document-names-no-did",
            "A genuine file whose text does not name its DID",
            "Without the DID there is no address to ask.",
            &unnamed_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &unnamed),
        case(
            "14-address-holds-another-did",
            "The address holds the history of a different DID",
            "It is not the DID the document names, so nothing there counts, even with the right one in hand.",
            &p.v2,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&other.jsonl(), &p.log)
        .carried(&p.did, &p.log),
        case(
            "15-two-histories-disagree-at-address",
            "The address holds two copies of the history that disagree",
            "Both verify, so neither can be relied on.",
            &backdated_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &p.log)
        .file("address/doc-2.jsonl", backdated.jsonl()),
        case(
            "16-document-and-history-name-different-dids",
            "The document's text names one DID and its history names another",
            "The history is genuine, but it is not from the DID the document names.",
            &misnamed_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&other.jsonl(), &misnamed)
        .carried(&p.did, &misnamed),
        case(
            "17-website-and-signing-key-taken",
            "The website is broken into and a signing key is taken",
            "Not solved here. The false version is at the real address and signed with a real key. A list that records the last good entry stops this (list case 24).",
            &in_use_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &in_use)
        .open("question 3"),
        case(
            "18-website-serves-old-files",
            "The website is broken into and serves old files, so an old version looks newest",
            "Not solved. The version is genuine, but nothing there shows that a later one exists.",
            &p.v1,
            [YES, NOT_CONFIRMED],
        )
        .at_address(&old_did, &p.log.first_entries(2))
        .open("question 3"),
    ]
}

/// The links between the document, its history and the DID.
async fn links() -> Vec<Case> {
    let p = Publisher::new().await;
    let k = [0, 1, 2].map(document_key);
    let first_keys = [&k[0], &k[1]];
    let advice = "Check it before use.";

    // The DID listed the new key by July, but not in its first version.
    let july = ["2025-07-10T09:00:00Z", "2025-07-15T09:00:00Z"];
    let (wrong_log, wrong_text) = started(&p.cites, july, [&k[2], &k[1]], advice, |t| t).await;
    let steady = p.did_with_both_keys().await;
    let (early_log, early_text) =
        started(&steady.cites(2), FIRST_DATES, first_keys, advice, |t| t).await;
    let made_up = format!("{}?versionId=1-{}", p.id, k[0].hash());
    let (made_up_log, made_up_text) =
        started(&made_up, FIRST_DATES, first_keys, advice, |t| t).await;
    let (elsewhere, elsewhere_text) = started(&p.cites, FIRST_DATES, first_keys, advice, |t| {
        t.replace("https://publisher.example/", "https://elsewhere.example/")
    })
    .await;

    // A later version names another DID, which lists the key that signs it.
    let other = other_did("other.example", &[&k[2]]).await;
    let mut moved = p.log.first_entries(3);
    let moved_text = text(&other.id, &moved.scid, "2.0", "Check it twice.")
        .replace("https://publisher.example/", "https://other.example/");
    moved
        .append(
            "2025-06-10T09:00:00Z",
            record(&other.id, "2.0", "final", &moved_text),
            json!({}),
            &k[2],
        )
        .await;

    vec![
        case(
            "19-cited-did-version-does-not-list-the-key",
            "The first entry cites a DID version that does not list its signing key",
            "The DID listed the key on the entry's date, but not in the version it cites.",
            &wrong_text,
            [NO, NOT_CONFIRMED],
        )
        .at_address(&p.did, &wrong_log),
        case(
            "20-cited-did-version-does-not-exist",
            "The first entry cites a DID version that is not in the DID history",
            "The identifier holds a hash, so nobody can guess it before the version exists.",
            &made_up_text,
            [NO, NOT_CONFIRMED],
        )
        .at_address(&p.did, &made_up_log),
        case(
            "21-dated-before-the-cited-did-version",
            "The first entry is dated before the DID version it cites",
            "The DID always listed the key. But nobody could cite that version so early, so the date is wrong.",
            &early_text,
            [NO, NOT_CONFIRMED],
        )
        .at_address(&steady.jsonl(), &early_log),
        case(
            "22-later-version-names-another-did",
            "A later version names a different DID from the first entry",
            "The first entry fixes the publisher. The other DID lists the key and holds the files, and still cannot take over.",
            &moved_text,
            [NO, NOT_CONFIRMED],
        )
        .at_address(&other.jsonl(), &moved)
        .carried(&p.did, &p.log)
        .warns(&["publisher-changed"]),
        case(
            "23-document-links-to-another-website",
            "The document links to its history on another website",
            "The link is only a hint. The DID's own address decides, and it holds this file.",
            &elsewhere_text,
            [YES, YES],
        )
        .at_address(&p.did, &elsewhere),
    ]
}
