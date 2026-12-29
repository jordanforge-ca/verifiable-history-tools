//! Writes `list-cases/`: a DID that names a signed list of its documents.
//!
//! `address/` and `carried/` are as in `address-cases/`.

use serde_json::{Map, Value, json};

use crate::sign::{Did, Key, Log, Style, Version, jsonl};
use crate::{Case, NOW, PUBLISHER, YEARS_LATER, record, text};

const FALSE: &str = "The widget is safe in water.";

fn document_key(i: u8) -> Key {
    Key::ml_dsa(&format!("document key {i}"))
}

fn list_key(i: u8) -> Key {
    Key::ml_dsa(&format!("list key {i}"))
}

fn next(key: &Key) -> Value {
    json!({ "nextKeyHashes": [key.hash()] })
}

/// The version record of a list. `records` are the ones this entry adds.
fn listing(did: &str, records: Value) -> Value {
    json!({ "version": "list", "status": "current", "title": "Documents", "publisher": did, "records": records })
}

fn needs_approver(approver: &Key) -> Value {
    json!({ "witness": { "threshold": 1, "witnesses": [{ "id": approver.hash() }] } })
}

/// The text of the copy, naming the DID as well as the history.
fn named(did: &str, scid: &str, version: &str, advice: &str) -> String {
    text(scid, version, advice).replace(
        "Document history:",
        &format!("Published by: {did}\nDocument history:"),
    )
}

/// A document in three versions. Every key signs once, and the next one is
/// known only by its hash. None is ever in the DID.
struct Document {
    log: Log,
    v1: String,
    v2: String,
    v3: String,
}

async fn document(did: &str, first_key: u8, extra: Value) -> Document {
    let k: Vec<Key> = (first_key..first_key + 5).map(document_key).collect();
    let mut first = record(did, "1.0", "draft", "");
    first.as_object_mut().expect("an object").remove("files");
    let mut log = Log::start("2025-02-01T09:00:00Z", first, &[&k[1]], extra, &k[0]).await;
    let v1 = named(did, &log.scid, "1.0", "Check the widget before use.");
    let v2 = named(did, &log.scid, "2.0", "Check the widget and its cable.");
    let v3 = named(did, &log.scid, "3.0", "Do not use the widget near water.");
    for (at, version, file, signer) in [
        ("2025-02-01T09:00:01Z", "1.0", &v1, 1),
        ("2025-06-01T09:00:00Z", "2.0", &v2, 2),
        ("2025-09-01T09:00:00Z", "3.0", &v3, 3),
    ] {
        log.append(
            at,
            record(did, version, "final", file),
            next(&k[signer + 1]),
            &k[signer],
        )
        .await;
    }
    Document { log, v1, v2, v3 }
}

/// A publisher with one list and two documents.
struct Publisher {
    id: String,
    did: String,
    /// Names two documents.
    list: Log,
    /// The same list, after it also recorded a good entry of the widget
    /// document: the one for version 2.0.
    recording: Log,
    approver: Key,
    widget: Document,
    cable: Document,
}

/// A key the DID lists for something else.
fn credential_key() -> Key {
    Key::ml_dsa("credential key")
}

async fn publisher() -> Publisher {
    let controller = Key::ml_dsa("DID update key");
    let approver = Key::ml_dsa("list approver key");
    let mut did = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &controller,
        &[&credential_key()],
        Style::Reference,
        None,
    )
    .await;
    let id = did.id.clone();
    let mut list = Log::start(
        "2025-01-06T09:00:00Z",
        listing(&id, json!([])),
        &[&list_key(1)],
        needs_approver(&approver),
        &list_key(0),
    )
    .await;
    // The only change the DID ever needs.
    did.services = vec![json!({
        "id": "#documents",
        "type": "DocumentList",
        "serviceEndpoint": "https://publisher.example/list.jsonl",
        "list": format!("doc-vh:{}", list.scid),
    })];
    did.update(
        "2025-01-06T10:00:00Z",
        &controller,
        &[&credential_key()],
        None,
    )
    .await;

    let widget = document(&id, 0, json!({})).await;
    let cable = document(&id, 10, json!({})).await;
    for (at, document, key) in [
        ("2025-02-01T09:00:02Z", &widget, 1),
        ("2025-03-01T09:00:00Z", &cable, 2),
    ] {
        let name = format!("doc-vh:{}", document.log.scid);
        list.append(
            at,
            listing(&id, json!([{ "log": name }])),
            next(&list_key(key + 1)),
            &list_key(key),
        )
        .await;
    }
    let mut recording = list.clone();
    recording
        .append(
            "2025-07-01T09:00:00Z",
            listing(
                &id,
                json!([{
                    "log": format!("doc-vh:{}", widget.log.scid),
                    "includes": widget.log.version_id(3),
                }]),
            ),
            next(&list_key(4)),
            &list_key(3),
        )
        .await;
    Publisher {
        id,
        did: did.jsonl(),
        list,
        recording,
        approver,
        widget,
        cable,
    }
}

impl Publisher {
    async fn approvals(&self, list: &Log) -> String {
        list.witness_file(&self.approver, list.lines.len()).await
    }

    /// A case for `vh check`, with the list and its approvals.
    async fn check(
        &self,
        names: [&'static str; 3],
        file: &str,
        history: &Log,
        list: &Log,
        five: &str,
    ) -> Case {
        let [name, title, description] = names;
        Case::new(
            name,
            title,
            description,
            file,
            history.jsonl(),
            self.did.clone(),
            five,
        )
        .file("list.jsonl", list.jsonl())
        .file("list-witness.json", self.approvals(list).await)
        .input("lists", json!(["list.jsonl"]))
    }

    /// What a thief with a used document key can make: another version in
    /// place of the entry that key once signed.
    async fn rewritten(&self) -> (Log, String) {
        let mut log = self.widget.log.first_entries(2);
        let file = named(&self.id, &log.scid, "3.0", FALSE);
        log.append(
            "2025-06-01T09:00:00Z",
            record(&self.id, "3.0", "final", &file),
            json!({}),
            &document_key(2),
        )
        .await;
        (log, file)
    }
}

pub async fn cases() -> Vec<Case> {
    let p = publisher().await;
    let mut cases = registered(&p).await;
    cases.extend(not_registered(&p).await);
    cases.extend(stolen_keys(&p).await);
    cases.extend(at_address(&p).await);
    cases
}

async fn registered(p: &Publisher) -> Vec<Case> {
    const NOT_RECORDED: [&str; 2] = ["signing-time-unconfirmed", "version-not-recorded-by-list"];
    let day_one = p.widget.log.first_entries(2);
    vec![
        p.check(
            [
                "01-registered-document",
                "A document the DID's list names, on its first day",
                "The DID names the list, and the list names the document. No document key is in the DID.",
            ],
            &p.widget.v1,
            &day_one,
            &p.list,
            "y?yyy",
        )
        .await
        .expect("publisherDid", p.id.as_str())
        .expect("recordedByList", false)
        .warns(&NOT_RECORDED),
        p.check(
            [
                "02-new-version-and-new-key",
                "Two versions and two keys later, with the same DID and list",
                "Neither the DID nor the list changed when the document and its keys did.",
            ],
            &p.widget.v3,
            &p.widget.log,
            &p.list,
            "y?yyy",
        )
        .await
        .expect("copyVersion", "3.0")
        .expect("publisherDid", p.id.as_str()),
        p.check(
            [
                "03-old-version-years-later",
                "The first version, checked from saved files years later",
                "Its keys were replaced twice since. No website is needed.",
            ],
            &p.widget.v1,
            &p.widget.log,
            &p.list,
            "yyyyy",
        )
        .await
        .input("want", "1.0")
        .input("now", YEARS_LATER),
        p.check(
            [
                "04-second-document-on-the-same-list",
                "Another document on the same list",
                "One list covers many documents. Each has its own history and keys.",
            ],
            &p.cable.v2,
            &p.cable.log,
            &p.list,
            "ynyyy",
        )
        .await
        .expect("publisherDid", p.id.as_str()),
        p.check(
            [
                "05-list-records-this-version",
                "The list also records the entry for this version",
                "No document key alone could then have made it.",
            ],
            &p.widget.v2,
            &p.widget.log,
            &p.recording,
            "ynyyy",
        )
        .await
        .expect("recordedByList", true),
        p.check(
            [
                "06-version-after-the-recorded-entry",
                "A version made after the entry the list records",
                "It still counts, because its history holds the recorded entry.",
            ],
            &p.widget.v3,
            &p.widget.log,
            &p.recording,
            "y?yyy",
        )
        .await
        .expect("recordedByList", false),
        p.check(
            [
                "07-history-older-than-the-recorded-entry",
                "A genuine copy with a history saved before the entry the list records",
                "The cost: it looks the same as a cut-off history. A newer copy of the history settles it.",
            ],
            &p.widget.v1,
            &day_one,
            &p.recording,
            "y???y",
        )
        .await,
    ]
}

async fn not_registered(p: &Publisher) -> Vec<Case> {
    // Another key in the DID starts a document of its own.
    let stray = Log::start(
        "2025-03-01T09:00:00Z",
        record(
            &p.id,
            "1.0",
            "final",
            "# Widget Safety Notice\n\nNobody asked for this.\n",
        ),
        &[&document_key(20)],
        json!({}),
        &credential_key(),
    )
    .await;
    let stray_file = "# Widget Safety Notice\n\nNobody asked for this.\n";
    let unlisted = document(&p.id, 30, json!({})).await;

    // Someone else's list, naming the same document.
    let stranger = Key::ml_dsa("other party document key");
    let widget = format!("doc-vh:{}", p.widget.log.scid);
    let other_list = Log::start(
        "2025-01-06T09:00:00Z",
        listing(&p.id, json!([{ "log": widget }])),
        &[&Key::ml_dsa("other party next key")],
        json!({}),
        &stranger,
    )
    .await;

    // The same list, with a different third entry.
    let mut forked = p.list.first_entries(2);
    forked
        .append(
            "2025-04-01T09:00:00Z",
            listing(&p.id, json!([])),
            json!({}),
            &list_key(2),
        )
        .await;

    // A document dated before its DID.
    let mut early = record(&p.id, "1.0", "final", stray_file);
    early["title"] = json!("Early notice");
    let early = Log::start(
        "2025-01-02T09:00:00Z",
        early,
        &[&document_key(21)],
        json!({}),
        &document_key(22),
    )
    .await;
    let mut early_list = p.list.clone();
    early_list
        .append(
            "2025-04-01T09:00:00Z",
            listing(&p.id, json!([{ "log": format!("doc-vh:{}", early.scid) }])),
            json!({}),
            &list_key(3),
        )
        .await;

    let without_list = |case: Case| Case {
        files: case
            .files
            .into_iter()
            .filter(|(name, _)| !name.starts_with("list"))
            .collect(),
        ..case
    };
    let replace = |mut case: Case, name: &str, contents: String| {
        let file = case.files.iter_mut().find(|(n, _)| *n == name);
        file.expect("the file is there").1 = contents;
        case
    };

    vec![
        p.check(
            [
                "08-another-listed-key-starts-a-document",
                "A key the DID lists for something else starts a document",
                "Being in the DID is not enough. The list does not name this document.",
            ],
            stray_file,
            &stray,
            &p.list,
            "y???y",
        )
        .await,
        p.check(
            [
                "09-document-not-on-the-list",
                "A document that names the DID, but is not on its list",
                "It may be false, or not registered yet. This copy of the list can't show which.",
            ],
            &unlisted.v3,
            &unlisted.log,
            &p.list,
            "y???y",
        )
        .await,
        replace(
            p.check(
                [
                    "10-list-entry-not-approved",
                    "The list entries that name documents lack the approver's signature",
                    "The list needs its approver from its first entry, so an unapproved entry does not count.",
                ],
                &p.widget.v3,
                &p.widget.log,
                &p.list,
                "y????",
            )
            .await,
            "list-witness.json",
            p.list.witness_file(&p.approver, 1).await,
        ),
        without_list(
            p.check(
                [
                    "11-list-not-saved",
                    "The DID names a list, but it was not saved with the copy",
                    "The cost of a list: readers must keep one more file.",
                ],
                &p.widget.v3,
                &p.widget.log,
                &p.list,
                "y???n",
            )
            .await,
        )
        .input("lists", json!([])),
        p.check(
            [
                "12-not-the-list-the-did-names",
                "Someone else's list names the document",
                "The DID gives the list's permanent ID, so no other list will do.",
            ],
            &p.widget.v3,
            &p.widget.log,
            &other_list,
            "y???n",
        )
        .await,
        p.check(
            [
                "13-two-lists-disagree",
                "Two copies of the list verify but differ",
                "The list was forked, so neither copy can be relied on.",
            ],
            &p.widget.v3,
            &p.widget.log,
            &p.list,
            "y???n",
        )
        .await
        .file("list-2.jsonl", forked.jsonl())
        .file("list-2-witness.json", p.approvals(&forked).await)
        .input("lists", json!(["list.jsonl", "list-2.jsonl"])),
        p.check(
            [
                "14-document-dated-before-its-did",
                "The list names a document that is dated before the DID existed",
                "The DID still comes first.",
            ],
            stray_file,
            &early,
            &early_list,
            "y?nny",
        )
        .await,
    ]
}

async fn stolen_keys(p: &Publisher) -> Vec<Case> {
    let (rewritten, false_file) = p.rewritten().await;
    let mut added = p.widget.log.first_entries(3);
    added
        .append(
            "2025-08-01T09:00:00Z",
            record(&p.id, "3.0", "final", &false_file),
            json!({}),
            &document_key(2),
        )
        .await;

    // The DID as it was before it named the list, and a document started with
    // the key it lists for something else.
    let mut old_did = p
        .check(
            [
                "19-old-did-history-hides-the-list",
                "An old DID history from before the list, and another key it lists",
                "Not solved. Without the list, any key the DID lists may publish. A DID that names its list before it lists other keys is not open to this.",
            ],
            "# Widget Safety Notice\n\nNobody asked for this.\n",
            &Log::start(
                "2025-03-01T09:00:00Z",
                record(
                    &p.id,
                    "1.0",
                    "final",
                    "# Widget Safety Notice\n\nNobody asked for this.\n",
                ),
                &[&document_key(20)],
                json!({}),
                &credential_key(),
            )
            .await,
            &p.list,
            "y????",
        )
        .await
        .warns(&["did-history-ends-before-entry"])
        .open("a signed list of documents");
    let first: Vec<String> = p.did.lines().take(1).map(str::to_string).collect();
    old_did.files[2].1 = jsonl(&first);

    vec![
        p.check(
            [
                "15-stolen-used-key-adds-a-version",
                "A stolen key that already signed adds a version to the full history",
                "Each entry must be signed with the key the last one committed to.",
            ],
            &false_file,
            &added,
            &p.list,
            "?????",
        )
        .await
        .warns(&["history-has-invalid-entries"]),
        p.check(
            [
                "16-stolen-used-key-rewrites-its-entry",
                "A stolen key makes another version in place of the entry it once signed",
                "Not solved until the list records a good entry (case 17). The reader has only this copy.",
            ],
            &false_file,
            &rewritten,
            &p.list,
            "y???y",
        )
        .await
        .warns(&["version-not-recorded-by-list"])
        .open("a signed list of documents"),
        p.check(
            [
                "17-rewritten-entry-after-the-list-records-the-good-one",
                "The same, after the list records the last good entry",
                "The history lacks the entry the list records, so it is refused.",
            ],
            &false_file,
            &rewritten,
            &p.recording,
            "y?nny",
        )
        .await,
        p.check(
            [
                "18-old-list-hides-the-recorded-entry",
                "The same, with a copy of the list from before that",
                "Not solved. Nothing in the saved files shows that the list is out of date.",
            ],
            &false_file,
            &rewritten,
            &p.recording.first_entries(3),
            "y???y",
        )
        .await
        .warns(&["version-not-recorded-by-list"])
        .open("a signed list of documents"),
        old_did,
    ]
}

/// The check at the publisher's address, for a DID that names a list.
async fn at_address(p: &Publisher) -> Vec<Case> {
    const YES: &str = "yes";
    const NO: &str = "no";
    const NOT_CONFIRMED: &str = "cant_tell";
    const OPEN: &str = "a signed list of documents";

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
    let site = |case: Case, history: &Log, list: &Log, approvals: &str| {
        case.file("address/did.jsonl", p.did.clone())
            .file("address/list.jsonl", list.jsonl())
            .file("address/list-witness.json", approvals.to_string())
            .file("address/doc.jsonl", history.jsonl())
            .input("atAddress", "address")
    };
    let carried = |case: Case, history: &Log, list: &Log, approvals: &str| {
        case.file("carried/did.jsonl", p.did.clone())
            .file("carried/list.jsonl", list.jsonl())
            .file("carried/list-witness.json", approvals.to_string())
            .file("carried/doc.jsonl", history.jsonl())
            .input("held", "carried")
    };
    let listed = p.approvals(&p.list).await;
    let recorded = p.approvals(&p.recording).await;
    let (rewritten, false_file) = p.rewritten().await;

    // The next key, which no one has seen yet, is taken too.
    let mut extended = p.widget.log.clone();
    let newest_false = named(&p.id, &extended.scid, "4.0", FALSE);
    extended
        .append(
            "2025-11-01T09:00:00Z",
            record(&p.id, "4.0", "final", &newest_false),
            json!({}),
            &document_key(4),
        )
        .await;

    // A document whose own history needs an approver for every version.
    let owner = Key::ml_dsa("document approver key");
    let strict = document(&p.id, 40, needs_approver(&owner)).await;
    let mut strict_list = p.list.clone();
    strict_list
        .append(
            "2025-04-01T09:00:00Z",
            listing(
                &p.id,
                json!([{ "log": format!("doc-vh:{}", strict.log.scid) }]),
            ),
            json!({}),
            &list_key(3),
        )
        .await;
    let strict_approvals = p.approvals(&strict_list).await;
    let mut strict_false = strict.log.clone();
    let strict_file = named(&p.id, &strict_false.scid, "4.0", FALSE);
    strict_false
        .append(
            "2025-11-01T09:00:00Z",
            record(&p.id, "4.0", "final", &strict_file),
            json!({}),
            &document_key(44),
        )
        .await;
    let owner_approved = strict.log.witness_file(&owner, 4).await;

    vec![
        site(
            case(
                [
                    "20-newest-version-at-the-address",
                    "The newest version, and the address was reached",
                    "The address holds this file, and the list there names the document.",
                ],
                &p.widget.v3,
                [YES, YES],
            ),
            &p.widget.log,
            &p.list,
            &listed,
        )
        .expect("confirmedBy", "address"),
        carried(
            case(
                [
                    "21-recorded-version-address-not-reached",
                    "A saved copy of a version the list records, and the address was not reached",
                    "The list confirms it. The address is not needed.",
                ],
                &p.widget.v2,
                [YES, NO],
            ),
            &p.widget.log,
            &p.recording,
            &recorded,
        )
        .expect("confirmedBy", "list"),
        carried(
            case(
                [
                    "22-unrecorded-version-address-not-reached",
                    "A saved copy of a version the list does not record, and the address was not reached",
                    "The list names the document but not this version, so it is not confirmed without the address.",
                ],
                &p.widget.v3,
                [NOT_CONFIRMED, NOT_CONFIRMED],
            ),
            &p.widget.log,
            &p.recording,
            &recorded,
        ),
        carried(
            site(
                case(
                    [
                        "23-stolen-key-false-copy-not-at-the-address",
                        "A stolen used key makes a false version, and the address was reached",
                        "The address does not hold it.",
                    ],
                    &false_file,
                    [NOT_CONFIRMED, NOT_CONFIRMED],
                ),
                &p.widget.log,
                &p.list,
                &listed,
            ),
            &rewritten,
            &p.list,
            &listed,
        ),
        site(
            case(
                [
                    "24-website-and-used-key-after-the-list-records",
                    "The website and a used key are taken, after the list records a good entry",
                    "The history served there lacks the entry the list records.",
                ],
                &false_file,
                [NO, NOT_CONFIRMED],
            ),
            &rewritten,
            &p.recording,
            &recorded,
        ),
        site(
            case(
                [
                    "25-website-and-next-key-taken",
                    "The website and the document's next key are taken",
                    "Not solved. The next key was never shown, but a thief who has it can use it. A document that needs its own approver stops this (case 26).",
                ],
                &newest_false,
                [NOT_CONFIRMED, NOT_CONFIRMED],
            ),
            &extended,
            &p.list,
            &listed,
        )
        .open(OPEN),
        site(
            case(
                [
                    "26-document-needs-its-own-approver",
                    "The same, and the document's own history needs an approver",
                    "The new entry has no approval, so it does not count. This is VH Log's own rule.",
                ],
                &strict_file,
                [NOT_CONFIRMED, NOT_CONFIRMED],
            ),
            &strict_false,
            &strict_list,
            &strict_approvals,
        )
        .file("address/doc-witness.json", owner_approved),
    ]
}
