//! Writes `address-cases/`: the check at the publisher's own address, with
//! optional approvers.
//!
//! `address/` holds what the address returned. `carried/` holds files that
//! came with a copy.

use serde_json::{Map, Value, json};

use crate::sign::{Did, Key, Log, Style, Version, jsonl};
use crate::{Case, NOW, PUBLISHER, draft, record};

const THEFT: &str = "2026-11-20T09:00:00Z";
const ADVICE: &str = "This widget is safe in water.";
const HISTORY_ADDRESS: &str = "https://publisher.example/notices/widget/doc.jsonl";
const FIRST_DATES: [&str; 2] = ["2025-01-10T09:00:00Z", "2025-01-15T09:00:00Z"];

const AT_ADDRESS: &str = "address/doc-witness.json";
const CARRIED: &str = "carried/doc-witness.json";
const YES: &str = "yes";
const NO: &str = "no";
const NOT_CONFIRMED: &str = "cant_tell";

fn text(did: &str, scid: &str, version: &str, advice: &str) -> String {
    format!(
        "# Widget Safety Notice\n\nVersion {version}\n\nPublished by: {did}\nDocument history: doc-vh:{scid}\nHistory address: {HISTORY_ADDRESS}\n\n{advice}\n"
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

    /// An approvals file, and how many approvals in it count.
    fn approvals(self, name: &'static str, approvals: String, count: u64) -> Case {
        self.file(name, approvals).expect("approvals", count)
    }
}

fn document_key(i: u8) -> Key {
    Key::ml_dsa(&format!("document key {i}"))
}

fn approvers(names: &[&str]) -> Vec<Key> {
    names
        .iter()
        .map(|name| Key::ml_dsa(&format!("approver {name}")))
        .collect()
}

/// The service that says a DID's documents need any 2 of these 3 approvers.
fn needs(names: [&str; 3]) -> Vec<Value> {
    let witnesses: Vec<Value> = approvers(&names)
        .iter()
        .map(|key| json!({ "id": key.hash() }))
        .collect();
    vec![json!({
        "id": "#document-approvers",
        "type": "DocumentApprovers",
        "serviceEndpoint": "https://publisher.example/",
        "witness": { "threshold": 2, "witnesses": witnesses },
    })]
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
    /// The `versionId` of the DID version that removed the old key.
    second_version: String,
    did: String,
    log: Log,
    v1: String,
    v2: String,
}

impl Publisher {
    /// `services` are in the DID from its first entry. `later` replaces them on
    /// 1 September 2025.
    async fn new(services: Vec<Value>, later: Option<Vec<Value>>) -> Publisher {
        let k = [0, 1, 2].map(document_key);
        let controller = Key::ml_dsa("DID update key");
        let mut did = Did::create_with(
            "2025-01-05T09:00:00Z",
            Version::V1_1,
            PUBLISHER,
            &controller,
            &[&k[0], &k[1]],
            Style::Reference,
            None,
            services,
        )
        .await;
        let id = did.id.clone();
        let cites = format!("{id}?versionId={}", did.version_id());
        did.update("2025-06-01T09:00:00Z", &controller, &[&k[2]], None)
            .await;
        let second_version = did.version_id();
        if let Some(later) = later {
            did.services = later;
            did.update("2025-09-01T09:00:00Z", &controller, &[&k[2]], None)
                .await;
        }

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
            second_version,
            did: did.jsonl(),
            log,
            v1,
            v2,
        }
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
    cases.extend(with_approvers().await);
    cases.extend(links().await);
    cases
}

/// The DID names no approvers.
async fn address_alone() -> Vec<Case> {
    let p = Publisher::new(vec![], None).await;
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
            "Not solved unless the DID names approvers (case 22). The false version is at the real address and signed with a real key.",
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

/// The DID says its documents need any 2 of 3 approvers.
async fn with_approvers() -> Vec<Case> {
    const FIRST: [&str; 3] = ["A", "B", "C"];
    const SECOND: [&str; 3] = ["D", "E", "F"];
    let two = approvers(&["A", "B"]);

    let p = Publisher::new(needs(FIRST), None).await;
    let genuine = p.log.approved_by(&two).await;
    let before_v2 = p.log.first_entries(3).approved_by(&two).await;
    let (stolen, stolen_text) = p.with_key_in_use().await;
    let one_twice = stolen.approved_by(&approvers(&["A", "A"])).await;
    let unknown = stolen
        .approved_by(&approvers(&["thief 1", "thief 2"]))
        .await;
    let by_two = stolen.approved_by(&two).await;
    let mut cases = vec![
        case(
            "19-approved-version",
            "The newest version, approved, and the address was reached",
            "Two of the three approvers the DID names approved it, and the address holds it.",
            &p.v2,
            [YES, YES],
        )
        .at_address(&p.did, &p.log)
        .approvals(AT_ADDRESS, genuine.clone(), 2)
        .expect("confirmedBy", "address, approvers"),
        case(
            "20-approved-address-not-reached",
            "A genuine copy with its approvals saved beside it, and the address was not reached",
            "Enough approvals confirm it without the address. They do not show whether anything is newer.",
            &p.v2,
            [YES, NOT_CONFIRMED],
        )
        .carried(&p.did, &p.log)
        .approvals(CARRIED, genuine.clone(), 2)
        .expect("confirmedBy", "approvers"),
        case(
            "21-not-approved-yet",
            "A genuine new version that has not been approved yet",
            "The cost of approvers: it is not confirmed until enough of them approve.",
            &p.v2,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &p.log)
        .approvals(AT_ADDRESS, before_v2, 0),
        case(
            "22-website-and-signing-key-taken-approvers-named",
            "The website and a signing key are taken, and the DID names approvers",
            "Without approvers this is case 17, which is not solved. Approvals of the genuine versions do not cover the false one.",
            &stolen_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &stolen)
        .approvals(AT_ADDRESS, genuine, 0),
        case(
            "23-one-approver-key-taken-too",
            "The same, and one approver's key is taken and used twice",
            "One approver counts once.",
            &stolen_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &stolen)
        .approvals(AT_ADDRESS, one_twice, 1),
        case(
            "24-thief-uses-own-approvers",
            "The same, approved by keys the DID does not name",
            "Only the approvers the DID names count.",
            &stolen_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &stolen)
        .approvals(AT_ADDRESS, unknown, 0),
        case(
            "25-two-approver-keys-taken-too",
            "The website, a signing key and two approvers' keys are taken",
            "Not solved. That is as many approvers as the DID asks for.",
            &stolen_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &stolen)
        .approvals(AT_ADDRESS, by_two, 2)
        .open("approvers named in the DID"),
    ];

    // The approvers are replaced on 1 September 2025.
    let p = Publisher::new(needs(FIRST), Some(needs(SECOND))).await;
    let former = p.log.approved_by(&two).await;
    let newest = p.log.approved_by(&approvers(&["D", "E"])).await;
    let (stolen, stolen_text) = p.backdated().await;
    let by_former = stolen.approved_by(&two).await;
    cases.extend([
        case(
            "26-replaced-approvers-keys-taken",
            "The website, an old signing key and two replaced approvers' keys are taken",
            "The approvers in the newest DID version count, whatever date the false version claims.",
            &stolen_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &stolen)
        .approvals(AT_ADDRESS, by_former.clone(), 0),
        case(
            "27-old-did-history-hides-new-approvers",
            "The same keys, and an old DID history that hides the change of approvers",
            "Not solved. Nothing in the saved files shows that the approvers were replaced.",
            &stolen_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .carried(&p.did_after(2), &stolen)
        .approvals(CARRIED, by_former, 2)
        .open("approvers named in the DID"),
        case(
            "28-new-approvers-have-not-approved",
            "A genuine version, approved only by approvers who were replaced since",
            "The cost of counting only the newest approvers.",
            &p.v1,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .carried(&p.did, &p.log)
        .approvals(CARRIED, former, 0),
        case(
            "29-new-approvers-approved-newest-version",
            "The same, after the new approvers approved the newest version",
            "An approval covers every earlier entry too, so approving the newest covers the whole history.",
            &p.v1,
            [YES, NO],
        )
        .carried(&p.did, &p.log)
        .approvals(CARRIED, newest, 2)
        .expect("confirmedBy", "approvers"),
    ]);

    // The DID first names approvers on 1 September 2025.
    let p = Publisher::new(vec![], Some(needs(FIRST))).await;
    let (stolen, stolen_text) = p.backdated().await;
    cases.extend([
        case(
            "30-false-version-dated-before-the-rule",
            "The website and an old signing key are taken, and the false version is dated before the DID named approvers",
            "The rule covers every version, whatever its date.",
            &stolen_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &stolen)
        .expect("approvals", 0),
        case(
            "31-old-did-history-hides-the-rule",
            "The same, and the website serves a DID history from before the rule",
            "Not solved. A DID that names its approvers from its first entry is not open to this.",
            &stolen_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did_after(2), &stolen)
        .open("approvers named in the DID"),
    ]);

    let mut unreadable = needs(FIRST);
    unreadable[0]["witness"]["threshold"] = json!(4);
    let p = Publisher::new(unreadable, None).await;
    cases.push(
        case(
            "32-approvers-cannot-be-read",
            "The DID asks for 4 approvals from 3 approvers",
            "A rule that makes no sense is never skipped.",
            &p.v2,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &p.log),
    );
    cases
}

/// The links between the document, its history and the DID.
async fn links() -> Vec<Case> {
    let p = Publisher::new(vec![], None).await;
    let k = [0, 1, 2].map(document_key);
    let first_keys = [&k[0], &k[1]];
    let advice = "Check it before use.";

    let wrong = format!("{}?versionId={}", p.id, p.second_version);
    let (wrong_log, wrong_text) = started(&wrong, FIRST_DATES, first_keys, advice, |t| t).await;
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
            "33-cited-did-version-does-not-list-the-key",
            "The first entry cites a DID version that does not list its signing key",
            "The DID listed the key on the entry's date, but not in the version it cites.",
            &wrong_text,
            [NO, NOT_CONFIRMED],
        )
        .at_address(&p.did, &wrong_log),
        case(
            "34-cited-did-version-does-not-exist",
            "The first entry cites a DID version that is not in the DID history",
            "The identifier holds a hash, so nobody can guess it before the version exists.",
            &made_up_text,
            [NO, NOT_CONFIRMED],
        )
        .at_address(&p.did, &made_up_log),
        case(
            "35-later-version-names-another-did",
            "A later version names a different DID from the first entry",
            "The first entry fixes the publisher. The other DID lists the key and holds the files, and still cannot take over.",
            &moved_text,
            [NO, NOT_CONFIRMED],
        )
        .at_address(&other.jsonl(), &moved)
        .carried(&p.did, &p.log)
        .warns(&["publisher-changed"]),
        case(
            "36-history-address-elsewhere",
            "The document says its history is on another website",
            "It must be under the address its DID gives. Otherwise a false copy could send the reader anywhere.",
            &elsewhere_text,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .at_address(&p.did, &elsewhere),
    ]
}
