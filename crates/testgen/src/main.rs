//! Writes `test-cases/`, `address-cases/`, `list-cases/` and `did-vh-cases/`. Run with `cargo run -p vh-testgen`.
//! With `--check` it writes nothing, and says which saved files differ.
//!
//! The expected answers are written by hand here. They say what the right
//! answer is, which for an open case is not what the checker says today.
//!
//! **The keys are made from fixed public labels. Never use them for real.**

mod address;
mod did_vh;
mod list;
#[cfg(test)]
mod log_rules;
mod saved;
mod sign;

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use serde_json::{Value, json};
use sign::{Did, Key, Log, Style, Version, jsonl};
use vh_core::keys::multihash;

const PUBLISHER: &str = "publisher.example";
const NOW: &str = "2026-12-01T00:00:00Z";
const YEARS_LATER: &str = "2036-12-01T00:00:00Z";

fn text(scid: &str, version: &str, advice: &str) -> String {
    format!(
        "# Widget Safety Notice\n\nVersion {version}\n\nDocument history: doc-vh:{scid}\n\n{advice}\n"
    )
}

fn draft(publisher: &str) -> Value {
    json!({ "version": "1.0", "status": "draft", "title": "Widget Safety Notice", "publisherDid": publisher })
}

fn record(publisher: &str, version: &str, status: &str, document: &str) -> Value {
    json!({
        "version": version,
        "status": status,
        "title": "Widget Safety Notice",
        "publisherDid": publisher,
        "files": [{ "hash": multihash(document.as_bytes()), "mediaType": "text/markdown" }],
    })
}

/// One document through three versions, with the signing key replaced.
struct Story {
    did: Did,
    k: [Key; 3],
    log: Log,
    v10: String,
    v11: String,
    v20: String,
}

#[derive(Clone, Copy)]
struct Setup {
    /// The key type used by the first document key, then the others.
    first: fn(&str) -> Key,
    rest: fn(&str) -> Key,
    did_keys: fn(&str) -> Key,
    did_version: Version,
    did_lists_first_key: bool,
    style: Style,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            first: Key::ml_dsa,
            rest: Key::ml_dsa,
            did_keys: Key::ml_dsa,
            did_version: Version::V1_1,
            did_lists_first_key: true,
            style: Style::Reference,
        }
    }
}

async fn story(setup: Setup) -> Story {
    let k = [
        (setup.first)("document key 0"),
        (setup.rest)("document key 1"),
        (setup.rest)("document key 2"),
    ];
    let controller = (setup.did_keys)("DID update key");
    let listed: Vec<&Key> = if setup.did_lists_first_key {
        vec![&k[0], &k[1]]
    } else {
        vec![&k[1]]
    };
    let mut did = Did::create(
        "2025-01-05T09:00:00Z",
        setup.did_version,
        PUBLISHER,
        &controller,
        &listed,
        setup.style,
        None,
    )
    .await;
    // The publisher replaces its signing key and removes the old ones.
    did.update("2025-06-01T09:00:00Z", &controller, &[&k[2]], None)
        .await;

    let id = did.id.clone();
    let mut log = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&did.cites(1)),
        &[&k[1]],
        json!({}),
        &k[0],
    )
    .await;
    let scid = log.scid.clone();
    let v10 = text(&scid, "1.0", "Check the widget before use.");
    let v11 = text(&scid, "1.1", "Check the widget and its cable before use.");
    let v20 = text(&scid, "2.0", "Do not use the widget near water.");
    log.append(
        "2025-01-15T09:00:00Z",
        record(&id, "1.0", "final", &v10),
        json!({}),
        &k[1],
    )
    .await;
    log.append(
        "2025-03-10T09:00:00Z",
        record(&id, "1.1", "final", &v11),
        json!({ "nextKeyHashes": [k[2].hash()] }),
        &k[1],
    )
    .await;
    log.append(
        "2025-06-10T09:00:00Z",
        record(&id, "2.0", "final", &v20),
        json!({}),
        &k[2],
    )
    .await;
    Story {
        did,
        k,
        log,
        v10,
        v11,
        v20,
    }
}

/// The five expected answers, in order: y(es), n(o), ? (can't tell).
fn answers(five: &str) -> serde_json::Map<String, Value> {
    ["what", "version", "publisher", "changes", "savedFiles"]
        .into_iter()
        .zip(five.chars())
        .map(|(name, c)| {
            let value = match c {
                'y' => "yes",
                'n' => "no",
                '?' => "cant_tell",
                _ => panic!("unknown answer"),
            };
            (name.to_string(), json!(value))
        })
        .collect()
}

struct Case {
    kind: &'static str,
    name: &'static str,
    title: &'static str,
    description: &'static str,
    open: Option<&'static str>,
    files: Vec<(&'static str, String)>,
    inputs: Value,
    expected: serde_json::Map<String, Value>,
    warnings: Vec<&'static str>,
}

impl Case {
    /// A case with the usual files: a copy, its history and the DID history.
    fn new(
        name: &'static str,
        title: &'static str,
        description: &'static str,
        document: &str,
        history: String,
        did_history: String,
        five: &str,
    ) -> Case {
        Case {
            kind: "check",
            name,
            title,
            description,
            open: None,
            files: vec![
                ("document.md", document.to_string()),
                ("doc.jsonl", history),
                ("did.jsonl", did_history),
            ],
            inputs: json!({
                "document": "document.md",
                "history": "doc.jsonl",
                "didHistories": ["did.jsonl"],
                "now": NOW,
            }),
            expected: answers(five),
            warnings: Vec::new(),
        }
    }

    fn input(mut self, name: &str, value: impl Into<Value>) -> Case {
        self.inputs[name] = value.into();
        self
    }

    fn file(mut self, name: &'static str, contents: String) -> Case {
        self.files.push((name, contents));
        self
    }

    fn expect(mut self, name: &str, value: impl Into<Value>) -> Case {
        self.expected.insert(name.to_string(), value.into());
        self
    }

    fn warns(mut self, codes: &[&'static str]) -> Case {
        self.warnings.extend_from_slice(codes);
        self
    }

    fn open(mut self, question: &'static str) -> Case {
        self.open = Some(question);
        self
    }

    fn write(&self, root: &std::path::Path) -> std::io::Result<()> {
        let folder = root.join(self.name);
        if folder.exists() {
            fs::remove_dir_all(&folder)?;
        }
        for (name, contents) in self.contents() {
            let path = folder.join(name);
            fs::create_dir_all(path.parent().expect("a folder"))?;
            fs::write(path, contents)?;
        }
        Ok(())
    }

    /// Every file of the case, and what it holds.
    fn contents(&self) -> Vec<(&'static str, String)> {
        let mut case = json!({
            "title": self.title,
            "description": self.description,
            "kind": self.kind,
            "status": if self.open.is_some() { "open" } else { "must-pass" },
            "inputs": self.inputs,
            "expected": self.expected,
            "warnings": self.warnings,
        });
        if let Some(question) = self.open {
            case["openQuestion"] = json!(question);
        }
        let pretty = serde_json::to_string_pretty(&case).expect("JSON");
        let mut files = self.files.clone();
        files.push(("expected.json", format!("{pretty}\n")));
        files
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::io::Result<ExitCode> {
    let check = match std::env::args().nth(1).as_deref() {
        None => false,
        Some("--check") => true,
        Some(other) => panic!("unknown argument {other}"),
    };
    let mut same = true;
    let root = |name| {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(name)
    };
    let mut cases = main_story().await;
    cases.extend(added_later().await);
    cases.extend(tampering().await);
    cases.extend(other_parties().await);
    cases.extend(did_rules().await);
    cases.extend(algorithms().await);
    cases.extend(backdating().await);
    cases.extend(hostile_did_histories().await);
    cases.extend(first_key_rule().await);
    cases.extend(short_did_histories().await);
    cases.extend(what_the_reader_brings().await);
    for (folder, cases) in [
        (root("test-cases"), cases),
        (root("address-cases"), address::cases().await),
        (root("list-cases"), list::cases().await),
        (root("did-vh-cases"), did_vh::cases().await),
    ] {
        if check {
            let differ = saved::differences(&folder, &cases)?;
            for name in &differ {
                println!("DIFFERS  {name}");
            }
            same &= differ.is_empty();
            println!("Compared {} cases with {}", cases.len(), folder.display());
            continue;
        }
        for case in &cases {
            case.write(&folder)?;
        }
        println!("Wrote {} cases to {}", cases.len(), folder.display());
    }
    Ok(if same {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

async fn main_story() -> Vec<Case> {
    let s = story(Setup::default()).await;
    let (h, d) = (s.log.jsonl(), s.did.jsonl());
    let id = s.did.id.as_str();
    vec![
        Case::new(
            "01-current-version",
            "The newest recorded version, asked whether it is the latest",
            "Latest is 'can't tell': saved files cannot show that nothing newer exists.",
            &s.v20,
            h.clone(),
            d.clone(),
            "y?yyy",
        )
        .expect("copyVersion", "2.0")
        .expect("publisherDid", id)
        .warns(&["signing-time-unconfirmed", "did-history-ends-before-entry"]),
        Case::new(
            "02-old-copy-wanting-latest",
            "An old copy, wanting the latest version",
            "Version 1.0 is a true copy, but the history records later versions.",
            &s.v10,
            h.clone(),
            d.clone(),
            "ynyyy",
        )
        .expect("copyVersion", "1.0"),
        Case::new(
            "03-old-copy-wanting-that-version",
            "An old copy, wanting that past version",
            "The reader asks for version 1.0 and has it. Its signing key was replaced since.",
            &s.v10,
            h.clone(),
            d.clone(),
            "yyyyy",
        )
        .input("want", "1.0")
        .warns(&["signing-time-unconfirmed", "signing-key-since-removed"]),
        Case::new(
            "04-version-on-a-date",
            "The version that applied on a given date",
            "On 2025-04-01 the latest version was 1.1, and a later entry shows nothing came between.",
            &s.v11,
            h.clone(),
            d.clone(),
            "yyyyy",
        )
        .input("date", "2025-04-01")
        .expect("copyVersion", "1.1"),
        Case::new(
            "05-wrong-version-for-a-date",
            "An older version offered for a later date",
            "Version 1.0 did not apply on 2025-04-01. Version 1.1 did.",
            &s.v10,
            h.clone(),
            d.clone(),
            "ynyyy",
        )
        .input("date", "2025-04-01"),
        Case::new(
            "06-altered-copy",
            "A copy with one word changed",
            "The bytes match no recorded version. That alone does not show who changed them or why.",
            &s.v20.replace("Do not use", "Do use"),
            h.clone(),
            d.clone(),
            "n??yy",
        ),
        Case::new(
            "07-line-endings-changed",
            "A copy saved with Windows line endings",
            "Exact bytes are compared, so CRLF does not match. The checker says why it might differ.",
            &s.v20.replace('\n', "\r\n"),
            h.clone(),
            d.clone(),
            "n??yy",
        )
        .warns(&["line-endings"]),
        Case::new(
            "08-website-gone",
            "Saved files checked years later, after keys were replaced",
            "No website and no current key is used. The DID has since removed the signing key.",
            &s.v11,
            h.clone(),
            d.clone(),
            "yyyyy",
        )
        .input("want", "1.1")
        .input("now", YEARS_LATER)
        .warns(&["signing-time-unconfirmed", "signing-key-since-removed"]),
        Case::new(
            "09-website-gone-no-did-history",
            "Years later, but the DID history was not saved",
            "The copy still matches the history, but nothing shows the DID listed the key.",
            &s.v11,
            h.clone(),
            String::new(),
            "yn??n",
        )
        .input("didHistories", json!([]))
        .input("now", YEARS_LATER),
    ]
}

async fn added_later() -> Vec<Case> {
    let s = story(Setup::default()).await;
    let id = s.did.id.clone();
    let corrected = s.v11.replace("cable", "power cable");
    let mut log = s.log.clone();
    let mut update = record(&id, "2.0", "final", &s.v20);
    update["files"]
        .as_array_mut()
        .expect("files")
        .push(json!({ "hash": multihash(corrected.as_bytes()), "mediaType": "text/markdown" }));
    log.append("2025-07-01T09:00:00Z", update, json!({}), &s.k[2])
        .await;
    log.append(
        "2025-08-01T09:00:00Z",
        record(&id, "3.0", "final", &text(&s.log.scid, "3.0", "Recalled.")),
        json!({}),
        &s.k[2],
    )
    .await;
    vec![
        Case::new(
            "41-file-added-after-the-date-asked",
            "A file added to a version after the date the reader asks about",
            "Version 2.0 applied then, but these bytes did not exist in the history yet.",
            &corrected,
            log.jsonl(),
            s.did.jsonl(),
            "y?yyy",
        )
        .input("date", "2025-06-20"),
    ]
}

async fn tampering() -> Vec<Case> {
    let s = story(Setup::default()).await;
    let d = s.did.jsonl();
    let lines = &s.log.lines;
    let broken = |name, title, description, history: Vec<String>| {
        Case::new(
            name,
            title,
            description,
            &s.v11,
            jsonl(&history),
            d.clone(),
            "?????",
        )
        .warns(&["history-has-invalid-entries"])
    };

    let mut edited = lines.clone();
    edited[1] = edited[1].replace("\"final\"", "\"withdrawn\"");
    let mut removed = lines.clone();
    removed.remove(1);
    let mut reordered = lines.clone();
    reordered.swap(1, 2);
    let mut shortened = lines.clone();
    shortened.pop();

    vec![
        broken(
            "10-history-entry-edited",
            "A history with one entry edited",
            "Entry 2 was changed after signing, so it and everything after it do not count.",
            edited,
        ),
        broken(
            "11-history-entry-removed",
            "A history with one entry removed",
            "Entry 2 is missing, so the chain breaks there.",
            removed,
        ),
        broken(
            "12-history-entries-reordered",
            "A history with two entries swapped",
            "Entries 2 and 3 are out of order, so the chain breaks there.",
            reordered,
        ),
        Case::new(
            "13-history-last-entry-removed",
            "A history with the newest entry cut off",
            "This cannot be detected from the file. So latest must stay 'can't tell'.",
            &s.v11,
            jsonl(&shortened),
            d.clone(),
            "y?yyy",
        ),
    ]
}

async fn other_parties() -> Vec<Case> {
    let s = story(Setup::default()).await;
    let d = s.did.jsonl();
    let id = s.did.id.clone();

    let other_key = Key::ml_dsa("other party document key");
    let other_next = Key::ml_dsa("other party next key");
    let other_controller = Key::ml_dsa("other party DID update key");
    let other = Did::create(
        "2025-01-02T09:00:00Z",
        Version::V1_1,
        "other.example",
        &other_controller,
        &[&other_key, &other_next],
        Style::Reference,
        None,
    )
    .await;

    // Another DID appends a version with its own key.
    let forged = text(&s.log.scid, "3.0", "The widget is safe in water.");
    let mut appended = s.log.clone();
    appended
        .append(
            "2025-07-01T09:00:00Z",
            record(&other.id, "3.0", "final", &forged),
            json!({}),
            &other_key,
        )
        .await;

    // Another DID makes a whole history of its own that names the real DID.
    let mut own = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&s.did.cites(1)),
        &[&other_next],
        json!({}),
        &other_key,
    )
    .await;
    let own_text = text(&own.scid, "1.0", "The widget is safe in water.");
    own.append(
        "2025-01-15T09:00:00Z",
        record(&id, "1.0", "final", &own_text),
        json!({}),
        &other_next,
    )
    .await;

    // The publisher lets a second DID add a version.
    let mut shared = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&s.did.cites(1)),
        &[&s.k[1]],
        json!({}),
        &s.k[0],
    )
    .await;
    shared
        .append(
            "2025-01-15T09:00:00Z",
            draft(&id),
            json!({ "nextKeyHashes": [other_key.hash()] }),
            &s.k[1],
        )
        .await;
    let shared_text = text(&shared.scid, "1.1", "Check the plug before use.");
    shared
        .append(
            "2025-02-01T09:00:00Z",
            record(&other.id, "1.1", "final", &shared_text),
            json!({}),
            &other_key,
        )
        .await;

    vec![
        Case::new(
            "14-other-did-adds-a-version",
            "Another DID adds a version to a real history",
            "Its key was never authorized, so the entry is refused.",
            &forged,
            appended.jsonl(),
            d.clone(),
            "?????",
        )
        .file("did-other.jsonl", other.jsonl())
        .input("didHistories", json!(["did.jsonl", "did-other.jsonl"]))
        .warns(&["history-has-invalid-entries"]),
        Case::new(
            "15-genuine-copy-beside-a-refused-entry",
            "A genuine copy, from a history with a refused entry on the end",
            "Earlier entries still count. What changed after them is unknown.",
            &s.v20,
            appended.jsonl(),
            d.clone(),
            "y?y??",
        )
        .warns(&["history-has-invalid-entries"]),
        Case::new(
            "16-other-did-own-history",
            "Another DID makes its own history that names the real DID",
            "The history verifies, but the real DID never listed the signing key.",
            &own_text,
            own.jsonl(),
            d.clone(),
            "y?nny",
        ),
        Case::new(
            "17-genuine-copy-wrong-history",
            "A genuine copy checked against that other history",
            "The copy names a different history, and its bytes are not in this one.",
            &s.v20,
            own.jsonl(),
            d.clone(),
            "n??ny",
        )
        .warns(&["copy-names-another-history"]),
        Case::new(
            "18-second-publisher-authorized",
            "A second DID the publisher authorized adds a version",
            "The first entry fixes the publisher, so the version is not from either DID.",
            &shared_text,
            shared.jsonl(),
            d.clone(),
            "y?nny",
        )
        .file("did-other.jsonl", other.jsonl())
        .input("didHistories", json!(["did.jsonl", "did-other.jsonl"]))
        .expect("publisherDid", Value::Null)
        .warns(&["publisher-changed"]),
    ]
}

async fn did_rules() -> Vec<Case> {
    let mut cases = Vec::new();

    // A DID with approvers (did:webvh witnesses).
    let k0 = Key::ml_dsa("document key 0");
    let k1 = Key::ml_dsa("document key 1");
    let added = Key::ml_dsa("key added without approval");
    let controller = Key::ml_dsa("DID update key");
    let witness = Key::ml_dsa("DID approver key");
    let mut did = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &controller,
        &[&k0, &k1],
        Style::Reference,
        Some(&witness),
    )
    .await;
    let approvals = did.witness_file(&witness, 1).await;
    let id = did.id.clone();
    let mut log = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&did.cites(1)),
        &[&k1],
        json!({}),
        &k0,
    )
    .await;
    let v10 = text(&log.scid, "1.0", "Check the widget before use.");
    let v11 = text(
        &log.scid,
        "1.1",
        "Check the widget and its cable before use.",
    );
    log.append(
        "2025-01-15T09:00:00Z",
        record(&id, "1.0", "final", &v10),
        json!({ "nextKeyHashes": [added.hash()] }),
        &k1,
    )
    .await;
    cases.push(
        Case::new(
            "19-approved-did-new-document-version",
            "A DID with a DID approver, and a document version signed with a document key",
            "DID approvers cover DID changes, not documents, so no new approval is needed.",
            &v10,
            log.jsonl(),
            did.jsonl(),
            "y?yyy",
        )
        .file("did-witness.json", approvals.clone())
        .input("didWitnesses", json!(["did-witness.json"])),
    );

    did.update(
        "2025-02-01T09:00:00Z",
        &controller,
        &[&k0, &k1, &added],
        None,
    )
    .await;
    log.append(
        "2025-03-10T09:00:00Z",
        record(&id, "1.1", "final", &v11),
        json!({}),
        &added,
    )
    .await;
    cases.push(
        Case::new(
            "20-did-key-added-without-approval",
            "A key added to the DID without the required approval",
            "The DID entry adding the key has no approval, so the key does not count. The approval may only be missing from the saved files, so this is not a no.",
            &v11,
            log.jsonl(),
            did.jsonl(),
            "y????",
        )
        .file("did-witness.json", approvals)
        .input("didWitnesses", json!(["did-witness.json"]))
        .warns(&["did-history-has-invalid-entries"]),
    );

    // The same key, listed only after the document entry's date.
    let mut late = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &controller,
        &[&k0, &k1],
        Style::Reference,
        None,
    )
    .await;
    late.update(
        "2025-04-01T09:00:00Z",
        &controller,
        &[&k0, &k1, &added],
        None,
    )
    .await;
    let late_id = late.id.clone();
    let mut early = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&late.cites(1)),
        &[&k1],
        json!({}),
        &k0,
    )
    .await;
    let early11 = text(
        &early.scid,
        "1.1",
        "Check the widget and its cable before use.",
    );
    early
        .append(
            "2025-01-15T09:00:00Z",
            draft(&late_id),
            json!({ "nextKeyHashes": [added.hash()] }),
            &k1,
        )
        .await;
    early
        .append(
            "2025-03-10T09:00:00Z",
            record(&late_id, "1.1", "final", &early11),
            json!({}),
            &added,
        )
        .await;
    cases.push(Case::new(
        "21-key-listed-only-later",
        "A key the DID listed only after the document entry's date",
        "The DID document as it stood on that date is what counts.",
        &early11,
        early.jsonl(),
        late.jsonl(),
        "y?nny",
    ));

    let s = story(Setup {
        did_lists_first_key: false,
        ..Setup::default()
    })
    .await;
    cases.push(Case::new(
        "22-first-key-not-listed",
        "A first entry signed by a key the DID does not list",
        "Every later key is listed. The answer is still no: no later entry can take over.",
        &s.v10,
        s.log.jsonl(),
        s.did.jsonl(),
        "ynnny",
    ));

    let s = story(Setup {
        style: Style::Embedded,
        ..Setup::default()
    })
    .await;
    cases.push(Case::new(
        "23-key-embedded-in-assertion-method",
        "A DID that embeds its keys in assertionMethod",
        "A key may be referenced or embedded. Both count.",
        &s.v10,
        s.log.jsonl(),
        s.did.jsonl(),
        "ynyyy",
    ));

    // A record that names no DID.
    let mut unnamed = Log::start(
        "2025-01-10T09:00:00Z",
        json!({ "version": "1.0", "status": "draft" }),
        &[&k1],
        json!({}),
        &k0,
    )
    .await;
    let unnamed_text = text(&unnamed.scid, "1.0", "Check the widget before use.");
    let mut unnamed_record = record(&id, "1.0", "final", &unnamed_text);
    unnamed_record
        .as_object_mut()
        .expect("an object")
        .remove("publisherDid");
    unnamed
        .append("2025-01-15T09:00:00Z", unnamed_record, json!({}), &k1)
        .await;
    cases.push(Case::new(
        "24-no-did-named",
        "A history whose records name no DID",
        "A valid doc-vh history need not name a DID. Then there is nothing to link.",
        &unnamed_text,
        unnamed.jsonl(),
        late.jsonl(),
        "y???n",
    ));

    // Approvers on the document history itself.
    let approver = Key::ml_dsa("document approver key");
    let plain = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &controller,
        &[&k0, &k1],
        Style::Reference,
        None,
    )
    .await;
    let id = plain.id.clone();
    let mut approved = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&plain.cites(1)),
        &[&k1],
        json!({ "witness": { "threshold": 1, "witnesses": [{ "id": approver.hash() }] } }),
        &k0,
    )
    .await;
    let text10 = text(&approved.scid, "1.0", "Check the widget before use.");
    approved
        .append(
            "2025-01-15T09:00:00Z",
            record(&id, "1.0", "final", &text10),
            json!({}),
            &k1,
        )
        .await;
    for (name, title, description, count, five) in [
        (
            "25-document-approvals-present",
            "A document history with approvers, all approvals present",
            "The approval on the last entry also covers the one before.",
            2,
            "y?yyy",
        ),
        (
            "26-document-approval-missing",
            "A document history with approvers, one approval missing",
            "Entry 2 lacks approval, so it does not count.",
            1,
            "?????",
        ),
    ] {
        cases.push(
            Case::new(
                name,
                title,
                description,
                &text10,
                approved.jsonl(),
                plain.jsonl(),
                five,
            )
            .file(
                "doc-witness.json",
                approved.witness_file(&approver, count).await,
            )
            .input("historyWitness", "doc-witness.json"),
        );
    }
    cases
}

async fn algorithms() -> Vec<Case> {
    let mut cases = Vec::new();

    let s = story(Setup {
        first: Key::ed25519,
        rest: Key::ed25519,
        did_keys: Key::ed25519,
        did_version: Version::V1_0,
        ..Setup::default()
    })
    .await;
    cases.push(Case::new(
        "27-ed25519-did-webvh-1.0",
        "Ed25519 only, with a did:webvh 1.0 DID",
        "Existing DIDs work.",
        &s.v10,
        s.log.jsonl(),
        s.did.jsonl(),
        "ynyyy",
    ));

    let s = story(Setup {
        first: Key::ed25519,
        ..Setup::default()
    })
    .await;
    cases.push(Case::new(
        "28-ed25519-then-ml-dsa",
        "A history that starts with Ed25519 and moves to ML-DSA-44",
        "Moving to a post-quantum key is allowed.",
        &s.v10,
        s.log.jsonl(),
        s.did.jsonl(),
        "ynyyy",
    ));

    // ML-DSA, then back to Ed25519.
    let k0 = Key::ml_dsa("document key 0");
    let back = Key::ed25519("classical key");
    let controller = Key::ml_dsa("DID update key");
    let did = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &controller,
        &[&k0, &back],
        Style::Reference,
        None,
    )
    .await;
    let id = did.id.clone();
    let mut log = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&did.cites(1)),
        &[&back],
        json!({}),
        &k0,
    )
    .await;
    let v10 = text(&log.scid, "1.0", "Check the widget before use.");
    log.append(
        "2025-01-15T09:00:00Z",
        record(&id, "1.0", "final", &v10),
        json!({}),
        &back,
    )
    .await;
    cases.push(
        Case::new(
            "29-document-history-drops-post-quantum",
            "A document history that drops the post-quantum signature",
            "Entry 2 has only an Ed25519 proof after ML-DSA, so it is refused.",
            &v10,
            log.jsonl(),
            did.jsonl(),
            "?????",
        )
        .warns(&["history-has-invalid-entries"]),
    );

    // The DID history does the same.
    let k1 = Key::ml_dsa("document key 1");
    let classical = Key::ed25519("classical DID update key");
    let mut dropped = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &controller,
        &[&k0],
        Style::Reference,
        None,
    )
    .await;
    dropped
        .update(
            "2025-01-06T09:00:00Z",
            &controller,
            &[&k0],
            Some(&classical),
        )
        .await;
    let dropped_history = dropped
        .append_by_hand("2025-01-07T09:00:00Z", &classical, &[&k0, &k1])
        .await;
    let id = dropped.id.clone();
    let mut log = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&dropped.cites(1)),
        &[&k1],
        json!({}),
        &k0,
    )
    .await;
    let v10 = text(&log.scid, "1.0", "Check the widget before use.");
    log.append(
        "2025-01-15T09:00:00Z",
        record(&id, "1.0", "final", &v10),
        json!({}),
        &k1,
    )
    .await;
    cases.push(
        Case::new(
            "30-did-history-drops-post-quantum",
            "A DID history that drops the post-quantum signature",
            "The Ed25519-only DID entry is refused, so the key it added does not count. A proper entry may be missing from the saved files, so this is not a no.",
            &v10,
            log.jsonl(),
            dropped_history,
            "y????",
        )
        .warns(&["did-history-has-invalid-entries"]),
    );
    cases
}

/// Open question 3. A stolen old key signs something and dates it back.
async fn backdating() -> Vec<Case> {
    let s = story(Setup::default()).await;
    let id = s.did.id.clone();
    let stolen = &s.k[1];
    let d = s.did.jsonl();
    let warns = ["signing-time-unconfirmed", "signing-key-since-removed"];

    // (a) A forged version grafted onto the real history.
    let forged = text(&s.log.scid, "1.1", "The widget is safe in water.");
    let mut fork = s.log.first_entries(2);
    fork.append(
        "2025-02-20T09:00:00Z",
        record(&id, "1.1", "final", &forged),
        json!({}),
        stolen,
    )
    .await;

    // (b) A whole new document. One stolen key is enough: the first entry can
    // record the file itself.
    let whole_text = "# Widget Safety Notice\n\nVersion 1.0\n\nThe widget is safe in water.\n";
    let attacker_next = Key::ml_dsa("attacker next key");
    let whole = Log::start(
        "2025-02-20T09:00:00Z",
        record(&s.did.cites(1), "1.0", "final", whole_text),
        &[&attacker_next],
        json!({}),
        stolen,
    )
    .await;

    // No backdating at all: the DID history is cut off before the removal.
    let cut = jsonl(&d.lines().take(1).map(str::to_string).collect::<Vec<_>>());
    let mut late = s.log.first_entries(2);
    let late_text = text(&late.scid, "1.1", "The widget is safe in water.");
    late.append(
        "2025-07-01T09:00:00Z",
        record(&id, "1.1", "final", &late_text),
        json!({}),
        stolen,
    )
    .await;

    vec![
        Case::new(
            "31-backdated-new-version",
            "A stolen old key backdates a new version onto a real history",
            "Right answer: the publisher cannot be confirmed. The checker says yes, with warnings.",
            &forged,
            fork.jsonl(),
            d.clone(),
            "y???y",
        )
        .warns(&warns)
        .open("question 3"),
        Case::new(
            "32-backdated-version-genuine-copy-held",
            "The same forgery, when the reader also holds the genuine history",
            "Two copies that both verify but differ show a fork. This needs the second copy.",
            &forged,
            fork.jsonl(),
            d.clone(),
            "?????",
        )
        .file("other-doc.jsonl", s.log.jsonl())
        .input("otherHistories", json!(["other-doc.jsonl"]))
        .warns(&["history-forked"]),
        Case::new(
            "33-backdated-new-document",
            "A stolen old key backdates a whole new document",
            "Right answer: the publisher cannot be confirmed. The checker says yes, with warnings.",
            whole_text,
            whole.jsonl(),
            d.clone(),
            "y???y",
        )
        .warns(&warns)
        .open("question 3"),
        Case::new(
            "34-removed-key-hidden-by-old-did-history",
            "A removed key is used, and the DID history given stops before the removal",
            "No backdating is needed. Right answer: cannot be confirmed. The checker says yes, with warnings.",
            &late_text,
            late.jsonl(),
            cut,
            "y???y",
        )
        .warns(&["signing-time-unconfirmed", "did-history-ends-before-entry"])
        .open("question 3"),
        Case::new(
            "36-old-and-full-did-history-together",
            "A shortened and a whole DID history are both supplied",
            "The longer one is used, whatever order they come in.",
            &late_text,
            late.jsonl(),
            jsonl(&d.lines().take(1).map(str::to_string).collect::<Vec<_>>()),
            "y?nny",
        )
        .file("did-full.jsonl", d.clone())
        .input("didHistories", json!(["did.jsonl", "did-full.jsonl"])),
        Case::new(
            "35-removed-key-with-full-did-history",
            "The same entry, checked with the whole DID history",
            "The DID had removed the key by that date, so the answer is no.",
            &late_text,
            late.jsonl(),
            d.clone(),
            "y?nny",
        ),
    ]
}

async fn hostile_did_histories() -> Vec<Case> {
    let s = story(Setup::default()).await;
    let d = s.did.jsonl();

    // An edited DID history.
    let other_key = Key::ml_dsa("other party document key");
    let edited = d.replace(&s.k[0].multikey, &other_key.multikey);

    // Another DID's history whose document claims the publisher's name.
    let other_controller = Key::ml_dsa("other party DID update key");
    let mut other = Did::create(
        "2025-01-02T09:00:00Z",
        Version::V1_1,
        "other.example",
        &other_controller,
        &[&other_key],
        Style::Reference,
        None,
    )
    .await;
    other.id = s.did.id.clone();
    let claiming = other
        .append_by_hand("2025-01-03T09:00:00Z", &other_controller, &[&other_key])
        .await;
    let mut own = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&s.did.cites(1)),
        &[&s.k[2]],
        json!({}),
        &other_key,
    )
    .await;
    let own_text = text(&own.scid, "1.0", "The widget is safe in water.");
    own.append(
        "2025-01-15T09:00:00Z",
        record(&s.did.id, "1.0", "final", &own_text),
        json!({}),
        &s.k[2],
    )
    .await;

    // Another DID records the publisher's genuine file as its own.
    let republisher = Did::create(
        "2025-01-02T09:00:00Z",
        Version::V1_1,
        "other.example",
        &other_controller,
        &[&other_key, &s.k[2]],
        Style::Reference,
        None,
    )
    .await;
    let mut copied = Log::start(
        "2025-07-01T09:00:00Z",
        record(&republisher.cites(1), "1.0", "final", &s.v10),
        &[&s.k[2]],
        json!({}),
        &other_key,
    )
    .await;
    copied
        .append(
            "2025-07-02T09:00:00Z",
            record(&republisher.id, "1.0", "final", &s.v10),
            json!({}),
            &s.k[2],
        )
        .await;

    // The same DID, with two different second entries.
    let k = &s.k;
    let controller = Key::ml_dsa("DID update key");
    let mut fork = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &controller,
        &[&k[0], &k[1]],
        Style::Reference,
        None,
    )
    .await;
    assert_eq!(fork.id, s.did.id);
    fork.update("2025-06-01T09:00:00Z", &controller, &[&k[1]], None)
        .await;

    vec![
        Case::new(
            "40-two-did-histories-disagree",
            "Two saved DID histories both verify but differ",
            "The DID history was forked, so neither copy can be relied on.",
            &s.v10,
            s.log.jsonl(),
            d.clone(),
            "yn??n",
        )
        .file("did-fork.jsonl", fork.jsonl())
        .input("didHistories", json!(["did.jsonl", "did-fork.jsonl"])),
        Case::new(
            "37-did-history-edited",
            "A DID history with a key swapped",
            "It no longer verifies, so it shows nothing.",
            &s.v10,
            s.log.jsonl(),
            edited,
            "yn??",
        )
        .expect("savedFiles", "no")
        .warns(&["did-history-unusable"]),
        Case::new(
            "38-other-history-claims-the-did-name",
            "Another DID's history writes the publisher's name in its document",
            "A DID's name is fixed by how its history began, so this one does not speak for it.",
            &own_text,
            own.jsonl(),
            claiming,
            "y???n",
        ),
        Case::new(
            "39-another-did-republishes-a-genuine-copy",
            "Another DID records the publisher's file in its own history",
            "That DID did publish it. It does not mean it wrote it, or was first.",
            &s.v10,
            copied.jsonl(),
            republisher.jsonl(),
            "y?yyy",
        )
        .expect("publisherDid", republisher.id.as_str())
        .warns(&["copy-names-another-history"]),
    ]
}

/// The decided rule: the DID exists first and already lists the first key.
async fn first_key_rule() -> Vec<Case> {
    let k0 = Key::ml_dsa("document key 0");
    let k1 = Key::ml_dsa("document key 1");
    let controller = Key::ml_dsa("DID update key");
    let mut cases = Vec::new();

    for (name, title, description, created, added, five) in [
        (
            "42-first-key-added-to-did-later",
            "The DID adds the first key after the history has started",
            "Listing the key afterwards does not repair the history.",
            "2025-01-05T09:00:00Z",
            Some("2025-02-01T09:00:00Z"),
            "y?nny",
        ),
        (
            "43-first-key-added-at-the-same-time",
            "The DID adds the first key at the same claimed time as the first entry",
            "On or before counts, so the same second is enough.",
            "2025-01-05T09:00:00Z",
            Some("2025-01-10T09:00:00Z"),
            "y?yyy",
        ),
        (
            "44-first-key-added-one-second-later",
            "The DID adds the first key one second after the first entry",
            "Claimed times are compared to the second, not only the day.",
            "2025-01-05T09:00:00Z",
            Some("2025-01-10T09:00:01Z"),
            "y?nny",
        ),
        (
            "45-did-created-after-first-entry",
            "The DID's own history starts after the document history",
            "The DID must exist first.",
            "2025-01-12T09:00:00Z",
            None,
            "y?nny",
        ),
    ] {
        let listed: &[&Key] = if added.is_some() { &[&k1] } else { &[&k0, &k1] };
        let mut did = Did::create(
            created,
            Version::V1_1,
            PUBLISHER,
            &controller,
            listed,
            Style::Reference,
            None,
        )
        .await;
        if let Some(at) = added {
            did.update(at, &controller, &[&k0, &k1], None).await;
        }
        let id = did.id.clone();
        let mut log = Log::start(
            "2025-01-10T09:00:00Z",
            draft(&did.cites(if added.is_some() { 2 } else { 1 })),
            &[&k1],
            json!({}),
            &k0,
        )
        .await;
        let v10 = text(&log.scid, "1.0", "Check the widget before use.");
        log.append(
            "2025-01-15T09:00:00Z",
            record(&id, "1.0", "final", &v10),
            json!({}),
            &k1,
        )
        .await;
        cases.push(Case::new(
            name,
            title,
            description,
            &v10,
            log.jsonl(),
            did.jsonl(),
            five,
        ));
    }

    // A second DID, which does list its key, tries to take the history over.
    let other_key = Key::ml_dsa("other party document key");
    let other_controller = Key::ml_dsa("other party DID update key");
    let mut publisher = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &controller,
        &[&k1],
        Style::Reference,
        None,
    )
    .await;
    // A later DID entry, so this history shows the first key was not listed.
    publisher
        .update(
            "2025-03-01T09:00:00Z",
            &controller,
            &[&k1, &Key::ml_dsa("document key 2")],
            None,
        )
        .await;
    let other = Did::create(
        "2025-01-02T09:00:00Z",
        Version::V1_1,
        "other.example",
        &other_controller,
        &[&other_key],
        Style::Reference,
        None,
    )
    .await;
    let mut log = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&publisher.cites(1)),
        &[&k1],
        json!({}),
        &k0,
    )
    .await;
    log.append(
        "2025-01-15T09:00:00Z",
        draft(&publisher.id),
        json!({ "nextKeyHashes": [other_key.hash()] }),
        &k1,
    )
    .await;
    let taken = text(&log.scid, "1.1", "Check the plug before use.");
    log.append(
        "2025-02-01T09:00:00Z",
        record(&other.id, "1.1", "final", &taken),
        json!({}),
        &other_key,
    )
    .await;
    cases.push(
        Case::new(
            "46-another-did-cannot-take-over",
            "A second DID adds a version to a history started with an unlisted key",
            "The second DID lists its own key. It still cannot take the history over.",
            &taken,
            log.jsonl(),
            publisher.jsonl(),
            "y?nny",
        )
        .file("did-other.jsonl", other.jsonl())
        .input("didHistories", json!(["did.jsonl", "did-other.jsonl"])),
    );
    cases.push(Case::new(
        "47-take-over-without-the-second-did-history",
        "The same, without the second DID's history",
        "The unlisted first key already settles it, so the answer is no, not can't tell.",
        &taken,
        log.jsonl(),
        publisher.jsonl(),
        "y?nnn",
    ));
    cases
}

/// The DID history given stops before an entry that depends on it, and never
/// lists the key. It may only be out of date, so the answer is not a no.
async fn short_did_histories() -> Vec<Case> {
    const WARNS: [&str; 1] = ["did-history-ends-before-entry"];
    let first_entry = |did: &Did| jsonl(&[did.jsonl().lines().next().expect("an entry").into()]);

    let s = story(Setup::default()).await;
    let other_key = Key::ml_dsa("other party document key");
    let stranger_file = "# Widget Safety Notice\n\nVersion 3.0\n\nThe widget is safe in water.\n";
    let stranger_log = Log::start(
        "2025-07-01T09:00:00Z",
        record(&s.did.id, "3.0", "final", stranger_file),
        &[&Key::ml_dsa("other party next key")],
        json!({}),
        &other_key,
    )
    .await;

    // The first key is added before the document history starts.
    let controller = Key::ml_dsa("DID update key");
    let mut did = Did::create(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &controller,
        &[&s.k[1]],
        Style::Reference,
        None,
    )
    .await;
    did.update(
        "2025-01-08T09:00:00Z",
        &controller,
        &[&s.k[0], &s.k[1]],
        None,
    )
    .await;
    let mut log = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&did.cites(2)),
        &[&s.k[1]],
        json!({}),
        &s.k[0],
    )
    .await;
    let v10 = text(&log.scid, "1.0", "Check the widget before use.");
    log.append(
        "2025-01-15T09:00:00Z",
        record(&did.id, "1.0", "final", &v10),
        json!({}),
        &s.k[1],
    )
    .await;

    vec![
        Case::new(
            "48-newer-key-missing-from-old-did-history",
            "A genuine version signed with a newer key, and a DID history saved before that key was added",
            "The saved DID history is only out of date. A no would be wrong.",
            &s.v20,
            s.log.jsonl(),
            first_entry(&s.did),
            "y????",
        )
        .warns(&WARNS),
        Case::new(
            "49-first-key-missing-from-old-did-history",
            "The first key was listed in time, but the DID history was saved before that",
            "The rule for the first entry cannot be checked with this copy.",
            &v10,
            log.jsonl(),
            first_entry(&did),
            "y????",
        )
        .warns(&WARNS),
        Case::new(
            "50-other-did-after-did-history-ends",
            "Another party names the real DID and dates its entry after the DID history ends",
            "From the saved files this looks the same as case 48. It is never a yes. A newer DID history would settle it.",
            stranger_file,
            stranger_log.jsonl(),
            s.did.jsonl(),
            "y????",
        )
        .warns(&WARNS),
    ]
}

/// A DID the reader expects, a first entry that cites no DID version, and
/// approvers the DID names.
async fn what_the_reader_brings() -> Vec<Case> {
    let s = story(Setup::default()).await;
    let (h, d) = (s.log.jsonl(), s.did.jsonl());
    let id = s.did.id.as_str();

    // A file that is not text cannot name its history or its DID.
    let picture = "<svg xmlns=\"http://www.w3.org/2000/svg\"><title>Widget label</title></svg>\n";
    let mut state = record(&s.did.cites(1), "1.0", "final", picture);
    state["files"][0]["mediaType"] = json!("image/svg+xml");
    let label = Log::start(
        "2025-01-10T09:00:00Z",
        state,
        &[&s.k[1]],
        json!({}),
        &s.k[0],
    )
    .await;

    let mut plain = Log::start(
        "2025-01-10T09:00:00Z",
        draft(id),
        &[&s.k[1]],
        json!({}),
        &s.k[0],
    )
    .await;
    let v10 = text(&plain.scid, "1.0", "Check the widget before use.");
    plain
        .append(
            "2025-01-15T09:00:00Z",
            record(id, "1.0", "final", &v10),
            json!({}),
            &s.k[1],
        )
        .await;

    let approver = Key::ml_dsa("approver A");
    let did = Did::create_with(
        "2025-01-05T09:00:00Z",
        Version::V1_1,
        PUBLISHER,
        &Key::ml_dsa("DID update key"),
        &[&s.k[0], &s.k[1]],
        Style::Reference,
        None,
        vec![json!({
            "id": "#document-approvers",
            "type": "DocumentApprovers",
            "serviceEndpoint": "https://publisher.example/",
            "witness": { "threshold": 1, "witnesses": [{ "id": approver.hash() }] },
        })],
    )
    .await;
    let mut log = Log::start(
        "2025-01-10T09:00:00Z",
        draft(&did.cites(1)),
        &[&s.k[1]],
        json!({}),
        &s.k[0],
    )
    .await;
    let approved = text(&log.scid, "1.0", "Check the widget before use.");
    log.append(
        "2025-01-15T09:00:00Z",
        record(&did.id, "1.0", "final", &approved),
        json!({}),
        &s.k[1],
    )
    .await;
    let approvals = log.witness_file(&approver, 2).await;
    let needs_approval = |name, title, description, five| {
        Case::new(
            name,
            title,
            description,
            &approved,
            log.jsonl(),
            did.jsonl(),
            five,
        )
    };

    vec![
        Case::new(
            "51-expected-did-matches",
            "The reader says which DID they expect, and it is the publisher",
            "Useful when the DID came from somewhere the reader already trusts.",
            &s.v20,
            h.clone(),
            d.clone(),
            "y?yyy",
        )
        .input("did", id),
        Case::new(
            "52-expected-did-differs",
            "The reader expects another DID",
            "The history is sound, but someone else published it.",
            &s.v20,
            h,
            d.clone(),
            "y?nyy",
        )
        .input("did", "did:web:other.example"),
        Case {
            files: vec![
                ("label.svg", picture.to_string()),
                ("doc.jsonl", label.jsonl()),
                ("did.jsonl", d.clone()),
            ],
            ..Case::new(
                "53-picture-with-expected-did",
                "A picture, whose text cannot be relied on to name its history",
                "The reader gives the DID instead.",
                picture,
                String::new(),
                String::new(),
                "y?yyy",
            )
            .input("document", "label.svg")
            .input("did", id)
        },
        Case::new(
            "54-first-entry-cites-no-did-version",
            "The first entry names the DID, but no version of it",
            "The version is what shows that the DID already listed the key. Without it, only a claimed date does.",
            &v10,
            plain.jsonl(),
            d,
            "y???y",
        ),
        needs_approval(
            "55-approval-missing",
            "The DID names an approver for its documents, and no approval was given",
            "The checker never skips a rule that the DID states.",
            "y??yy",
        )
        .expect("approvals", 0),
        needs_approval(
            "56-approval-given",
            "The same, with the approver's signature",
            "An approval of the newest entry covers those before it.",
            "y?yyy",
        )
        .file("doc-witness.json", approvals)
        .input("historyWitness", "doc-witness.json")
        .expect("approvals", 1)
        .expect("confirmedBy", "approvers"),
    ]
}
