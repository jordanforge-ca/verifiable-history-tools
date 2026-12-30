//! Writes `did-vh-cases/`: a publisher whose DID is a `did:vh`, so its name
//! gives no web address.
//!
//! `fetched/` holds files from a website. `carried/` holds files that came with
//! a copy.

use serde_json::{Map, Value, json};

use crate::sign::{Key, Log, did_document};
use crate::{Case, NOW, YEARS_LATER, draft, record};

const METHOD: (&str, &str) = ("method", "did:vh:1.0");
const TEMPLATE: &str = "did:vh:{SCID}";
const DID_STARTS: &str = "2025-01-05T09:00:00Z";
const FALSE: &str = "The widget is safe in water.";
const LIMITS: &str = "did:vh, a DID with no web address";
const YES: &str = "yes";
const NO: &str = "no";
const NOT_CONFIRMED: &str = "cant_tell";

fn document_key(i: u8) -> Key {
    Key::ml_dsa(&format!("document key {i}"))
}

fn did_key(i: u8) -> Key {
    Key::ml_dsa(&format!("did:vh update key {i}"))
}

fn approver(i: u8) -> Key {
    Key::ml_dsa(&format!("did:vh document approver {i}"))
}

fn next(key: &Key) -> Value {
    json!({ "nextKeyHashes": [key.hash()] })
}

/// The document names a website that has nothing to do with the DID, to show
/// that it is not relied on.
fn text(did: &str, scid: &str, version: &str, advice: &str) -> String {
    format!(
        "# Widget Safety Notice\n\nVersion {version}\n\nPublished by: {did}\nDocument history: doc-vh:{scid}\nHistory address: https://files.example/widget/doc.jsonl\n\n{advice}\n"
    )
}

/// A `did:vh` history being written. Every update key signs once.
#[derive(Clone)]
struct Did {
    id: String,
    log: Log,
}

impl Did {
    async fn create(keys: &[&Key], services: &[Value], extra: Value) -> Did {
        let first = did_document(TEMPLATE, keys, services);
        let log = Log::start_as(
            METHOD,
            DID_STARTS,
            first,
            &[&did_key(1)],
            extra,
            &did_key(0),
        )
        .await;
        Did {
            id: format!("did:vh:{}", log.scid),
            log,
        }
    }

    /// The DID, citing its first version.
    fn cites(&self) -> String {
        format!("{}?versionId={}", self.id, self.log.version_id(1))
    }

    async fn update(&mut self, at: &str, keys: &[&Key], services: &[Value], extra: Value) {
        let number = self.log.lines.len() as u8;
        let mut parameters = next(&did_key(number + 1));
        let given = parameters.as_object_mut().expect("an object");
        given.extend(extra.as_object().expect("an object").clone());
        let document = did_document(&self.id, keys, services);
        self.log
            .append(at, document, parameters, &did_key(number))
            .await;
    }
}

/// A document in two versions, signed with keys 0, 1 and 2.
struct Document {
    log: Log,
    v1: String,
    v2: String,
}

async fn document(publisher: &str) -> Document {
    let k = [0, 1, 2].map(document_key);
    let did = publisher.split('?').next().expect("a DID");
    let mut log = Log::start(
        "2025-01-10T09:00:00Z",
        draft(publisher),
        &[&k[1]],
        json!({}),
        &k[0],
    )
    .await;
    let v1 = text(did, &log.scid, "1.0", "Check the widget before use.");
    let v2 = text(did, &log.scid, "2.0", "Do not use the widget near water.");
    for (at, version, file, parameters, key) in [
        ("2025-01-15T09:00:00Z", "1.0", &v1, next(&k[2]), &k[1]),
        ("2025-06-10T09:00:00Z", "2.0", &v2, json!({}), &k[2]),
    ] {
        log.append(at, record(did, version, "final", file), parameters, key)
            .await;
    }
    Document { log, v1, v2 }
}

/// The publisher in the base: the DID lists the document's keys, and removes
/// the old ones on 1 June 2025.
async fn publisher(services: &[Value], extra: Value) -> Did {
    let k = [0, 1, 2].map(document_key);
    let mut did = Did::create(&[&k[0], &k[1]], services, extra).await;
    did.update("2025-06-01T09:00:00Z", &[&k[2]], services, json!({}))
        .await;
    did
}

/// What a thief with the removed document key can make, with its true date.
async fn after_removal(did: &Did, document: &Document) -> (Log, String) {
    let mut log = document.log.first_entries(1);
    let file = text(&did.id, &log.scid, "1.0", FALSE);
    log.append(
        "2025-09-01T09:00:00Z",
        record(&did.id, "1.0", "final", &file),
        json!({}),
        &document_key(1),
    )
    .await;
    (log, file)
}

pub async fn cases() -> Vec<Case> {
    let mut cases = base().await;
    cases.extend(did_history_rules().await);
    cases.extend(heartbeat().await);
    cases.extend(signed_list().await);
    cases.extend(confirming().await);
    cases
}

fn check(names: [&'static str; 3], file: &str, history: &Log, did: &Log, five: &str) -> Case {
    let [name, title, description] = names;
    Case::new(
        name,
        title,
        description,
        file,
        history.jsonl(),
        did.jsonl(),
        five,
    )
}

async fn base() -> Vec<Case> {
    let did = publisher(&[], json!({})).await;
    let id = did.id.as_str();
    let doc = document(&did.cites()).await;
    let (removed, removed_text) = after_removal(&did, &doc).await;

    // Another party names the DID in a history of its own.
    let thief = ["thief key 0", "thief key 1"].map(Key::ml_dsa);
    let stray_file = "# Widget Safety Notice\n\nNobody asked for this.\n";
    let stray = Log::start(
        "2025-03-01T09:00:00Z",
        record(id, "1.0", "final", stray_file),
        &[&thief[1]],
        json!({}),
        &thief[0],
    )
    .await;

    // A DID that names a website in its services, and later moves.
    let site = |host: &str| {
        vec![json!({
            "id": "#website",
            "type": "LinkedDomains",
            "serviceEndpoint": format!("https://{host}/"),
        })]
    };
    let k = [0, 1, 2].map(document_key);
    let all = [&k[0], &k[1], &k[2]];
    let mut moved = Did::create(&all, &site("old-ministry.example"), json!({})).await;
    moved
        .update(
            "2025-04-01T09:00:00Z",
            &all,
            &site("new-ministry.example"),
            json!({}),
        )
        .await;
    let moved_doc = document(&moved.cites()).await;

    vec![
        check(
            [
                "01-current-version",
                "The newest recorded version, checked from saved files",
                "The rules for the keys in a DID are the same for did:vh. The first entry cites a DID version.",
            ],
            &doc.v2,
            &doc.log,
            &did.log,
            "y?yyy",
        )
        .expect("copyVersion", "2.0")
        .expect("publisherDid", id)
        .warns(&["signing-time-unconfirmed"]),
        check(
            [
                "02-old-version-years-later",
                "The first version, checked from saved files years later",
                "Its key was removed from the DID since. No website is needed.",
            ],
            &doc.v1,
            &doc.log,
            &did.log,
            "yyyyy",
        )
        .input("want", "1.0")
        .input("now", YEARS_LATER),
        check(
            [
                "03-website-moved",
                "A version signed after the publisher moved to another website",
                "The DID holds no domain name, so it stays the same.",
            ],
            &moved_doc.v2,
            &moved_doc.log,
            &moved.log,
            "y?yyy",
        )
        .expect("publisherDid", moved.id.as_str()),
        check(
            [
                "04-other-party-names-the-did",
                "Another party's own history names the DID",
                "The DID never listed the key.",
            ],
            stray_file,
            &stray,
            &did.log,
            "y?nny",
        ),
        check(
            [
                "05-removed-key",
                "A version signed with a key the DID had removed",
                "The DID history shows the removal.",
            ],
            &removed_text,
            &removed,
            &did.log,
            "y?nny",
        ),
        check(
            [
                "06-removed-key-hidden-by-old-did-history",
                "The same, with a DID history saved before the removal",
                "Not solved, as in test case 34. A heartbeat stops it (case 13).",
            ],
            &removed_text,
            &removed,
            &did.log.first_entries(1),
            "y???y",
        )
        .warns(&["did-history-ends-before-entry"])
        .open(LIMITS),
    ]
}

async fn did_history_rules() -> Vec<Case> {
    let k = [0, 1, 2].map(document_key);
    let did = publisher(&[], json!({})).await;
    let doc = document(&did.cites()).await;

    // The same DID history, with a different second entry.
    let mut forked = Did {
        id: did.id.clone(),
        log: did.log.first_entries(1),
    };
    let all = [&k[0], &k[1], &k[2]];
    forked
        .update("2025-05-01T09:00:00Z", &all, &[], json!({}))
        .await;

    let mut wrong_id = did_document(TEMPLATE, &all, &[]);
    wrong_id["id"] = json!("did:vh:{SCID}?src=https://publisher.example");
    let wrong_id = Log::start_as(
        METHOD,
        DID_STARTS,
        wrong_id,
        &[&did_key(1)],
        json!({}),
        &did_key(0),
    )
    .await;
    let wrong_doc = document(&format!(
        "did:vh:{}?versionId={}",
        wrong_id.scid,
        wrong_id.version_id(1)
    ))
    .await;

    let witness = Key::ml_dsa("did:vh DID approver key");
    let approved = publisher(
        &[],
        json!({ "witness": { "threshold": 1, "witnesses": [{ "id": witness.hash() }] } }),
    )
    .await;
    let approved_doc = document(&approved.cites()).await;

    let mut closed = did.clone();
    closed
        .update(
            "2025-06-05T09:00:00Z",
            &[&k[2]],
            &[],
            json!({ "deactivated": true }),
        )
        .await;

    vec![
        check(
            [
                "07-two-did-histories-disagree",
                "Two copies of the DID history verify but differ",
                "The DID history was forked, so neither copy can be relied on.",
            ],
            &doc.v1,
            &doc.log,
            &did.log,
            "yn??n",
        )
        .file("did-2.jsonl", forked.log.jsonl())
        .input("didHistories", json!(["did.jsonl", "did-2.jsonl"])),
        check(
            [
                "08-did-document-has-another-id",
                "The DID document's id has a location added to the DID",
                "The id must be the DID and nothing else, so the DID history does not verify.",
            ],
            &wrong_doc.v2,
            &wrong_doc.log,
            &wrong_id,
            "y???n",
        )
        .warns(&["did-history-unusable"]),
        check(
            [
                "09-did-key-added-with-approval",
                "The DID needs an approver, who approved the entry that added the key",
                "Approvers of the DID work as VH Log defines them.",
            ],
            &approved_doc.v2,
            &approved_doc.log,
            &approved.log,
            "y?yyy",
        )
        .file(
            "did-witness.json",
            approved.log.witness_file(&witness, 2).await,
        )
        .input("didWitnesses", json!(["did-witness.json"])),
        check(
            [
                "10-did-key-added-without-approval",
                "The same, without approval for the entry that added the key",
                "The entry does not count. The approval may only be missing from the saved files, so this is not a no.",
            ],
            &approved_doc.v2,
            &approved_doc.log,
            &approved.log,
            "y????",
        )
        .file(
            "did-witness.json",
            approved.log.witness_file(&witness, 1).await,
        )
        .input("didWitnesses", json!(["did-witness.json"]))
        .warns(&["did-history-has-invalid-entries"]),
        check(
            [
                "11-did-deactivated-before-the-version",
                "A version dated after the DID was deactivated",
                "A deactivated DID publishes nothing more.",
            ],
            &doc.v2,
            &doc.log,
            &closed.log,
            "y?nny",
        ),
    ]
}

/// The DID promises an entry at least every three months.
async fn heartbeat() -> Vec<Case> {
    let k = [0, 1, 2].map(document_key);
    let mut did = Did::create(&[&k[0], &k[1]], &[], json!({ "heartbeat": "P3M" })).await;
    did.update("2025-04-01T09:00:00Z", &[&k[2]], &[], json!({}))
        .await;
    let doc = document(&did.cites()).await;
    let (removed, removed_text) = after_removal(&did, &doc).await;
    vec![
        check(
            [
                "12-heartbeat-genuine-version-years-later",
                "The DID promises regular entries, and the files were saved years ago",
                "The version is dated before the DID history fell silent, so it still counts.",
            ],
            &doc.v2,
            &doc.log,
            &did.log,
            "yyyyy",
        )
        .input("want", "2.0")
        .input("now", YEARS_LATER)
        .warns(&["did-heartbeat-missed"]),
        check(
            [
                "13-heartbeat-exposes-an-old-did-history",
                "Case 06, for a DID that promises regular entries",
                "The version is dated after the old DID history promised a newer entry, so that history can't vouch for it.",
            ],
            &removed_text,
            &removed,
            &did.log.first_entries(1),
            "y????",
        )
        .warns(&["did-heartbeat-missed"]),
    ]
}

/// A DID that lists no document keys and names a list. The list is made after
/// the DID, so the DID names it in its second entry.
struct Listed {
    did: Did,
    doc: Document,
    list: Log,
    list_approver: Key,
}

async fn listed() -> Listed {
    let list_key = |i: u8| Key::ml_dsa(&format!("list key {i}"));
    let list_approver = Key::ml_dsa("list approver key");
    let mut did = Did::create(&[], &[], json!({})).await;
    let cites = did.cites();
    let listing = |records: Value| json!({ "publisherDid": cites, "records": records });
    let mut list = Log::start(
        "2025-01-06T09:00:00Z",
        listing(json!([])),
        &[&list_key(1)],
        json!({ "witness": { "threshold": 1, "witnesses": [{ "id": list_approver.hash() }] } }),
        &list_key(0),
    )
    .await;
    let doc = document(&cites).await;
    let name = format!("doc-vh:{}", doc.log.scid);
    for (at, record, key) in [
        ("2025-01-10T09:00:01Z", json!({ "log": name }), 1),
        (
            "2025-07-01T09:00:00Z",
            json!({ "log": name, "includes": doc.log.version_id(3) }),
            2,
        ),
    ] {
        list.append(
            at,
            listing(json!([record])),
            next(&list_key(key + 1)),
            &list_key(key),
        )
        .await;
    }
    let service = json!({
        "id": "#documents",
        "type": "DocumentList",
        "serviceEndpoint": {
            "log": format!("list-vh:{}", list.scid),
            "src": "https://files.example/list",
        },
    });
    did.update("2025-01-06T10:00:00Z", &[], &[service], json!({}))
        .await;
    Listed {
        did,
        doc,
        list,
        list_approver,
    }
}

async fn signed_list() -> Vec<Case> {
    let l = listed().await;
    let approvals = l.list.witness_file(&l.list_approver, 3).await;
    let with_list = |case: Case| {
        case.file("list.jsonl", l.list.jsonl())
            .file("list-witness.json", approvals.clone())
            .input("lists", json!(["list.jsonl"]))
    };
    let unlisted_file = "# Widget Safety Notice\n\nNobody asked for this.\n";
    let unlisted = Log::start(
        "2025-03-01T09:00:00Z",
        record(&l.did.cites(), "1.0", "final", unlisted_file),
        &[&document_key(21)],
        json!({}),
        &document_key(20),
    )
    .await;
    vec![
        with_list(check(
            [
                "14-document-on-the-signed-list",
                "The did:vh DID names a signed list, and the list names the document",
                "The signed list works the same. The first entry cites a DID version.",
            ],
            &l.doc.v2,
            &l.doc.log,
            &l.did.log,
            "y?yyy",
        ))
        .expect("publisherDid", l.did.id.as_str())
        .expect("recordedByList", true),
        with_list(check(
            [
                "15-document-not-on-the-signed-list",
                "A document that names the DID, but is not on its list",
                "It may be false, or not registered yet.",
            ],
            unlisted_file,
            &unlisted,
            &l.did.log,
            "y???y",
        )),
    ]
}

/// With no address in the DID, only approvers or the list can
/// confirm a document.
async fn confirming() -> Vec<Case> {
    let case = |names: [&'static str; 3], document: &str, right: [&str; 2]| Case {
        kind: "address",
        name: names[0],
        title: names[1],
        description: names[2],
        open: None,
        files: vec![("document.md", document.to_string())],
        inputs: json!({ "document": "document.md", "now": NOW }),
        expected: Map::from_iter([
            ("publisher".to_string(), json!(right[0])),
            ("newest".to_string(), json!(right[1])),
        ]),
        warnings: Vec::new(),
    };
    let plain = publisher(&[], json!({})).await;
    let plain_doc = document(&plain.cites()).await;

    let people = [0, 1, 2].map(approver);
    let witnesses: Vec<Value> = people.iter().map(|k| json!({ "id": k.hash() })).collect();
    let needs = json!({
        "id": "#document-approvers",
        "type": "DocumentApprovers",
        "serviceEndpoint": "https://files.example/",
        "witness": { "threshold": 2, "witnesses": witnesses },
    });
    let did = publisher(&[needs], json!({})).await;
    let doc = document(&did.cites()).await;
    let two = doc.log.approved_by(&people[..2]).await;

    // A thief has the document key in use, and one approver's key.
    let mut stolen = doc.log.clone();
    let stolen_file = text(&did.id, &stolen.scid, "3.0", FALSE);
    stolen
        .append(
            "2025-11-01T09:00:00Z",
            record(&did.id, "3.0", "final", &stolen_file),
            json!({}),
            &document_key(2),
        )
        .await;
    let one = stolen.approved_by(&people[2..]).await;

    let l = listed().await;
    let list_approvals = l.list.witness_file(&l.list_approver, 3).await;

    vec![
        case(
            [
                "16-website-holds-the-files",
                "A website holds the genuine files, and the DID names no approvers or list",
                "The DID doesn't say which website is the publisher's, so no website can confirm the file.",
            ],
            &plain_doc.v2,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .file("fetched/did.jsonl", plain.log.jsonl())
        .file("fetched/doc.jsonl", plain_doc.log.jsonl())
        .input("atAddress", "fetched"),
        case(
            [
                "17-approved-version",
                "Two of the three approvers the DID names approved a saved copy",
                "Approvals confirm it with no website. They don't show whether anything is newer.",
            ],
            &doc.v2,
            [YES, NOT_CONFIRMED],
        )
        .file("carried/did.jsonl", did.log.jsonl())
        .file("carried/doc.jsonl", doc.log.jsonl())
        .file("carried/doc-witness.json", two.clone())
        .input("held", "carried")
        .expect("confirmedBy", "approvers")
        .expect("approvals", 2),
        case(
            [
                "18-approved-older-version",
                "The same for an older version, with files from a website",
                "The files count the same wherever they come from. The history shows a later version.",
            ],
            &doc.v1,
            [YES, NO],
        )
        .file("fetched/did.jsonl", did.log.jsonl())
        .file("fetched/doc.jsonl", doc.log.jsonl())
        .file("fetched/doc-witness.json", two)
        .input("atAddress", "fetched")
        .expect("confirmedBy", "approvers"),
        case(
            [
                "19-stolen-key-and-one-approver-key",
                "A false version made with the document key in use and one approver's key",
                "The DID needs two approvers. Without a web address to break into, this is what stops a stolen key.",
            ],
            &stolen_file,
            [NOT_CONFIRMED, NOT_CONFIRMED],
        )
        .file("carried/did.jsonl", did.log.jsonl())
        .file("carried/doc.jsonl", stolen.jsonl())
        .file("carried/doc-witness.json", one)
        .input("held", "carried")
        .expect("approvals", 1),
        case(
            [
                "20-version-recorded-by-the-list",
                "A saved copy of a version the DID's list records",
                "The list confirms it with no website.",
            ],
            &l.doc.v2,
            [YES, NOT_CONFIRMED],
        )
        .file("carried/did.jsonl", l.did.log.jsonl())
        .file("carried/list.jsonl", l.list.jsonl())
        .file("carried/list-witness.json", list_approvals)
        .file("carried/doc.jsonl", l.doc.log.jsonl())
        .input("held", "carried")
        .expect("confirmedBy", "list"),
    ]
}

/// Rules of `did:vh` that no case covers.
#[cfg(test)]
mod tests {
    use vh_core::did_history::DidHistory;
    use vh_core::keys::multihash;

    use super::*;
    use crate::sign::time;

    fn load(log: &Log) -> Result<DidHistory, String> {
        DidHistory::load(log.jsonl().as_bytes(), &[], time(NOW))
    }

    async fn first(version: (&str, &str), id: &str, extra: Value) -> Log {
        let document = did_document(id, &[], &[]);
        Log::start_as(
            version,
            DID_STARTS,
            document,
            &[&did_key(1)],
            extra,
            &did_key(0),
        )
        .await
    }

    #[tokio::test]
    async fn a_history_that_breaks_a_did_vh_rule_is_refused() {
        let good = first(METHOD, TEMPLATE, json!({})).await;
        let history = load(&good).expect("valid");
        assert!(history.is_for(&format!("did:vh:{}", good.scid)));
        assert!(!history.is_for(&format!("did:webvh:{}:publisher.example", good.scid)));

        let other = format!("did:vh:{}", multihash(b"another"));
        for (log, expected) in [
            (first(METHOD, &other, json!({})).await, "id is not"),
            (
                first(METHOD, "did:webvh:{SCID}:publisher.example", json!({})).await,
                "id is not",
            ),
            (
                first(METHOD, TEMPLATE, json!({ "portable": true })).await,
                "'portable' is not defined",
            ),
            (
                first(METHOD, TEMPLATE, json!({ "specVersion": "vh-log:1.0" })).await,
                "'specVersion' is not defined",
            ),
            (
                first(("method", "did:vh:1.0-rc1"), TEMPLATE, json!({})).await,
                "method is malformed",
            ),
            (
                first(("method", "did:vh:01.0"), TEMPLATE, json!({})).await,
                "method is malformed",
            ),
            (
                first(("method", "did:vh:2.0"), TEMPLATE, json!({})).await,
                "not supported",
            ),
        ] {
            let why = load(&log).err().expect("refused");
            assert!(why.contains(expected), "{why} / {expected}");
        }
    }

    #[tokio::test]
    async fn a_did_vh_document_is_not_a_did_webvh_one() {
        // The method in the first entry decides which rules apply.
        for method in ["did:webvh:1.0", "vh-log:1.0"] {
            let log = first(("method", method), TEMPLATE, json!({})).await;
            assert!(load(&log).is_err(), "{method}");
        }
    }
}
