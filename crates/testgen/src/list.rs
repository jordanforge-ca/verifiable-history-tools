//! Writes `list-cases/`: a DID that names a signed list of its documents.
//!
//! `address/` and `carried/` are as in `address-cases/`.

use serde_json::{Map, Value, json};

use crate::sign::{Did, Key, Log, Style, Version, jsonl};
use crate::{Case, NOW, PUBLISHER, YEARS_LATER, record, text};

const FALSE: &str = "The widget is safe in water.";
const STRAY: &str = "# Widget Safety Notice\n\nNobody asked for this.\n";

fn document_key(i: u8) -> Key {
    Key::ml_dsa(&format!("document key {i}"))
}

fn list_key(i: u8) -> Key {
    Key::ml_dsa(&format!("list key {i}"))
}

fn next(key: &Key) -> Value {
    json!({ "nextKeyHashes": [key.hash()] })
}

/// The state of a list entry. `records` are the ones this entry adds.
fn listing(did: &str, records: Value) -> Value {
    json!({ "publisherDid": did, "records": records })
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

/// `cites` is the publisher as the first entry names it: the DID, with the
/// version it cites.
async fn document(cites: &str, first_key: u8, extra: Value) -> Document {
    let did = cites.split('?').next().expect("a DID");
    let k: Vec<Key> = (first_key..first_key + 5).map(document_key).collect();
    let mut first = record(cites, "1.0", "draft", "");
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
    /// The DID, citing each of its versions in turn.
    cites: [String; 3],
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

#[derive(Clone, Copy, PartialEq)]
enum Setup {
    /// The DID names its list before it lists any key.
    ListFirst,
    /// The publisher started without a list, so the DID listed a key first.
    MovedUp,
    /// The list needs no endorser, which is against the rules.
    NoEndorser,
    /// The list's endorser also signs the list, which is against the rules.
    SelfApproved,
    /// The DID also names approvers for its documents.
    ApproversInDid,
}

async fn publisher(setup: Setup) -> Publisher {
    let controller = Key::ml_dsa("DID update key");
    let approver = match setup {
        Setup::SelfApproved => list_key(1),
        _ => Key::ml_dsa("list approver key"),
    };
    let credential = credential_key();
    let before: &[&Key] = match setup {
        Setup::MovedUp => &[&credential],
        _ => &[],
    };
    let mut did = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &controller,
        before,
        Style::Reference,
        None,
    )
    .await;
    let id = did.id.clone();
    let from = did.cites(1);
    let mut list = Log::start(
        "2025-01-06T09:00:00Z",
        listing(&from, json!([])),
        &[&list_key(1)],
        match setup {
            Setup::NoEndorser => json!({}),
            _ => needs_approver(&approver),
        },
        &list_key(0),
    )
    .await;
    // The only change the DID needs for its documents, however many.
    did.services = vec![json!({
        "id": "#documents",
        "type": "DocumentList",
        "serviceEndpoint": {
            "log": format!("list-vh:{}", list.scid),
            "src": "https://publisher.example/list",
        },
    })];
    if setup == Setup::ApproversInDid {
        did.services.push(json!({
            "id": "#document-approvers",
            "type": "DocumentApprovers",
            "serviceEndpoint": "https://publisher.example/",
            "witness": needs_approver(&Key::ml_dsa("approver A"))["witness"],
        }));
    }
    did.update("2025-01-06T10:00:00Z", &controller, before, None)
        .await;
    did.update("2025-01-07T09:00:00Z", &controller, &[&credential], None)
        .await;

    let widget = document(&did.cites(2), 0, json!({})).await;
    let cable = document(&did.cites(2), 10, json!({})).await;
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
    let mut p = Publisher {
        id,
        did: did.jsonl(),
        cites: [1, 2, 3].map(|n| did.cites(n)),
        recording: list.clone(),
        list,
        approver,
        widget,
        cable,
    };
    p.recording = p
        .listed(&p.list, "2025-07-01T09:00:00Z", p.checkpoint(3), json!({}))
        .await;
    p
}

impl Publisher {
    /// A record of entry `number` of the widget document's history as good.
    fn checkpoint(&self, number: usize) -> Value {
        json!({
            "log": format!("doc-vh:{}", self.widget.log.scid),
            "includes": self.widget.log.version_id(number),
        })
    }

    /// The list with one more entry, signed with its next key. That entry adds
    /// `added`, unless it is null.
    async fn listed(&self, list: &Log, at: &str, added: Value, parameters: Value) -> Log {
        let mut list = list.clone();
        let key = u8::try_from(list.lines.len()).expect("a short list");
        let records = match added {
            Value::Null => json!([]),
            record => json!([record]),
        };
        let mut all = next(&list_key(key + 1));
        for (name, value) in parameters.as_object().expect("an object") {
            all[name] = value.clone();
        }
        list.append(at, listing(&self.id, records), all, &list_key(key))
            .await;
        list
    }

    /// A document that nobody asked for, started with the key the DID lists for
    /// something else. `cites` is a DID version that lists it.
    async fn stray(&self, cites: &str) -> Log {
        Log::start(
            "2025-03-01T09:00:00Z",
            record(cites, "1.0", "final", STRAY),
            &[&document_key(20)],
            json!({}),
            &credential_key(),
        )
        .await
    }

    /// The DID history as it was after its first entry.
    fn did_as_created(&self) -> String {
        let first = self.did.lines().next().expect("an entry");
        jsonl(&[first.to_string()])
    }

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
    let p = publisher(Setup::ListFirst).await;
    let mut cases = registered(&p).await;
    cases.extend(not_registered(&p).await);
    cases.extend(stolen_keys(&p).await);
    cases.extend(at_address(&p).await);
    cases.extend(checkpoints_and_endings(&p).await);
    cases.extend(setups(&p).await);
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
    let stray = p.stray(&p.cites[2]).await;
    let unlisted = document(&p.cites[1], 30, json!({})).await;

    // Someone else's list, naming the same document.
    let stranger = Key::ml_dsa("other party document key");
    let widget = format!("doc-vh:{}", p.widget.log.scid);
    let other_list = Log::start(
        "2025-01-06T09:00:00Z",
        listing(&p.cites[0], json!([{ "log": widget }])),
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
    let mut early = record(&p.cites[1], "1.0", "final", STRAY);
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
            STRAY,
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
                    "The list entries that name documents lack the endorser's signature",
                    "The list needs its endorser from its first entry, so an entry without that signature does not count.",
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
                "The list names a document that is dated before the DID version it cites",
                "Nobody could have cited that version so early, so the date is wrong. The list still vouches for the document.",
            ],
            STRAY,
            &early,
            &early_list,
            "y?yyy",
        )
        .await
        .warns(&["dated-before-cited-did-version"]),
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

    // The DID as it was before it named the list.
    let moved_up = publisher(Setup::MovedUp).await;
    let mut old_did = moved_up
        .check(
            [
                "19-old-did-history-hides-the-list",
                "A publisher that listed a key before it had a list, and an old DID history from that time",
                "Not solved. Without the list, that key may publish. A DID that names its list before it lists any key is not open to this (case 35).",
            ],
            STRAY,
            &moved_up.stray(&moved_up.cites[0]).await,
            &moved_up.list,
            "y????",
        )
        .await
        .warns(&["did-history-ends-before-entry"])
        .open("a signed list of documents");
    old_did.files[2].1 = moved_up.did_as_created();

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
    let strict = document(&p.cites[1], 40, needs_approver(&owner)).await;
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

/// More than one checkpoint, documents taken off the list, and lists that end.
async fn checkpoints_and_endings(p: &Publisher) -> Vec<Case> {
    let nothing = json!({});
    let widget = format!("doc-vh:{}", p.widget.log.scid);
    let withdrawn = || json!({ "log": widget, "withdrawn": true });
    let again = p
        .listed(
            &p.recording,
            "2025-10-01T09:00:00Z",
            p.checkpoint(4),
            nothing.clone(),
        )
        .await;
    let off = p
        .listed(
            &p.list,
            "2025-08-01T09:00:00Z",
            withdrawn(),
            nothing.clone(),
        )
        .await;
    let recorded_then_off = p
        .listed(&p.recording, "2025-08-01T09:00:00Z", withdrawn(), nothing)
        .await;
    let closed = p
        .listed(
            &p.list,
            "2025-08-01T09:00:00Z",
            Value::Null,
            json!({ "deactivated": true, "nextKeyHashes": [] }),
        )
        .await;
    let silent = p
        .listed(
            &p.list,
            "2025-05-01T09:00:00Z",
            Value::Null,
            json!({ "heartbeat": "P3M" }),
        )
        .await;
    let through_v2 = p.widget.log.first_entries(3);

    vec![
        p.check(
            [
                "27-second-checkpoint-keeps-older-copies",
                "The list records two entries, and an older copy has a history with only the first",
                "Recording a newer entry takes nothing away from copies saved before it.",
            ],
            &p.widget.v2,
            &through_v2,
            &again,
            "y?yyy",
        )
        .await
        .expect("recordedByList", true),
        p.check(
            [
                "28-document-taken-off-the-list",
                "The document was taken off the list, which records none of its entries",
                "Nothing shows which of its versions the publisher still stands behind.",
            ],
            &p.widget.v2,
            &p.widget.log,
            &off,
            "yn??y",
        )
        .await
        .warns(&["document-withdrawn"]),
        p.check(
            [
                "29-recorded-version-of-a-document-taken-off",
                "The same, but the list had recorded this version first",
                "The publisher did publish it, so the answer stays yes, with a warning.",
            ],
            &p.widget.v2,
            &p.widget.log,
            &recorded_then_off,
            "yny?y",
        )
        .await
        .expect("recordedByList", true)
        .warns(&["document-withdrawn"]),
        p.check(
            [
                "30-list-closed-after-this-version",
                "A version dated before the list was closed",
                "Closing a list does not undo what it named. The reader gets a warning.",
            ],
            &p.widget.v2,
            &through_v2,
            &closed,
            "y?yyy",
        )
        .await
        .warns(&["list-ended"]),
        p.check(
            [
                "31-version-dated-after-the-list-closed",
                "A version dated after the list was closed",
                "A closed list vouches for nothing new.",
            ],
            &p.widget.v3,
            &p.widget.log,
            &closed,
            "y???y",
        )
        .await
        .warns(&["list-ended"]),
        p.check(
            [
                "32-version-after-a-missed-list-heartbeat",
                "The list promised a new entry every three months, and this version is dated after it stopped",
                "The copy of the list is out of date, or the list was abandoned. Older versions still count.",
            ],
            &p.widget.v3,
            &p.widget.log,
            &silent,
            "y???y",
        )
        .await
        .warns(&["list-ended"]),
        p.check(
            [
                "33-version-before-a-missed-list-heartbeat",
                "The same list, and a version dated before it stopped",
                "It was made while the list was kept up, so it still counts.",
            ],
            &p.widget.v2,
            &through_v2,
            &silent,
            "y?yyy",
        )
        .await
        .warns(&["list-ended"]),
    ]
}

/// How a DID and its list are set up, and what that prevents.
async fn setups(p: &Publisher) -> Vec<Case> {
    // A used list key names a false document. The endorser never saw it.
    let false_document = document(&p.cites[1], 50, json!({})).await;
    let mut forged = p.list.first_entries(2);
    let name = format!("doc-vh:{}", false_document.log.scid);
    forged
        .append(
            "2025-03-01T09:00:00Z",
            listing(&p.id, json!([{ "log": name }])),
            json!({}),
            &list_key(2),
        )
        .await;
    let mut stolen = p
        .check(
            [
                "34-stolen-list-key-without-the-endorser",
                "A stolen list key that was already used names a false document",
                "The endorser did not sign that entry, so it does not count.",
            ],
            &false_document.v3,
            &false_document.log,
            &forged,
            "y????",
        )
        .await;
    stolen.files[4].1 = p.approvals(&forged.first_entries(2)).await;

    let mut old_did = p
        .check(
            [
                "35-list-named-before-any-key",
                "An old DID history from before the list, when the DID listed no key yet",
                "The same attempt as case 19. With no key in it, the old DID history confirms nothing.",
            ],
            STRAY,
            &p.stray(&p.cites[2]).await,
            &p.list,
            "y????",
        )
        .await;
    old_did.files[2].1 = p.did_as_created();

    let mut cases = vec![stolen, old_did];
    for (setup, names, five) in [
        (
            Setup::NoEndorser,
            [
                "36-list-without-an-endorser",
                "A list that needs no endorser",
                "One stolen list key could then name any document, so such a list is refused.",
            ],
            "y???n",
        ),
        (
            Setup::SelfApproved,
            [
                "37-list-endorser-also-signs-the-list",
                "A list whose endorser's key also signs the list",
                "One key would then do both jobs. The checker sees only keys. Who holds them is the organization's policy.",
            ],
            "y???n",
        ),
    ] {
        let q = publisher(setup).await;
        let case = q
            .check(names, &q.widget.v3, &q.widget.log, &q.list, five)
            .await;
        cases.push(case);
    }

    let q = publisher(Setup::ApproversInDid).await;
    cases.push(
        q.check(
            [
                "38-approvers-in-the-did-and-a-list",
                "A DID that names a list, and approvers for its documents too",
                "With a list, only the list's endorser counts. The others are not used, and the reader is told.",
            ],
            &q.widget.v3,
            &q.widget.log,
            &q.list,
            "y?yyy",
        )
        .await
        .warns(&["approvers-not-used"]),
    );
    let q = publisher(Setup::MovedUp).await;
    cases.push(
        q.check(
            [
                "39-list-added-to-an-older-did",
                "A publisher that started without a list and added one later",
                "It works, and the checker says what an old DID history could hide (case 19).",
            ],
            &q.widget.v3,
            &q.widget.log,
            &q.list,
            "y?yyy",
        )
        .await
        .warns(&["keys-listed-before-list"]),
    );
    cases
}
