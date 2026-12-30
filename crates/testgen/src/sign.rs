//! A very small signer, only for making test fixtures.
//!
//! **Every key here can be recreated by anyone from its label. Never use one
//! for anything real.**

use std::sync::Arc;
use std::time::SystemTime;

use affinidi_data_integrity::{DataIntegrityProof, SignOptions};
use affinidi_secrets_resolver::secrets::Secret;
use didwebvh_rs::{
    DIDWebVHState, Multibase,
    log_entry::LogEntryMethods,
    parameters::Parameters,
    witness::{Witness, Witnesses},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use vh_core::keys::{jcs_hash, multihash};
use vh_core::time::{Time, parse_version_time};

pub use didwebvh_rs::Version;

pub struct Key {
    secret: Secret,
    pub multikey: String,
}

impl Key {
    pub fn ml_dsa(label: &str) -> Key {
        Key::new(Secret::generate_ml_dsa_44(None, Some(&seed(label))))
    }

    pub fn ed25519(label: &str) -> Key {
        Key::new(Secret::generate_ed25519(None, Some(&seed(label))))
    }

    fn new(mut secret: Secret) -> Key {
        let multikey = secret.get_public_multikey().expect("public key");
        let fragment = if multikey.starts_with('u') {
            "vm"
        } else {
            &multikey
        };
        secret.id = format!("did:key:{multikey}#{fragment}");
        Key { secret, multikey }
    }

    /// The commitment used in `nextKeyHashes` and witness lists.
    pub fn hash(&self) -> String {
        multihash(self.multikey.as_bytes())
    }

    pub async fn sign(&self, data: &Value, created: &str) -> Value {
        let options = SignOptions::new().with_created(system_time(created));
        let proof = DataIntegrityProof::sign(data, &self.secret, options)
            .await
            .expect("signing works");
        serde_json::to_value(proof).expect("a proof is JSON")
    }
}

fn seed(label: &str) -> [u8; 32] {
    Sha256::digest(format!("verifiable-history-tools test key: {label}")).into()
}

pub fn time(text: &str) -> Time {
    parse_version_time(text).expect("a fixture time")
}

/// A VH Log being written.
#[derive(Clone)]
pub struct Log {
    pub scid: String,
    pub lines: Vec<String>,
    ids: Vec<String>,
}

impl Log {
    /// Writes the first entry. `extra` holds parameters such as `witness`.
    pub async fn start(at: &str, state: Value, next: &[&Key], extra: Value, key: &Key) -> Log {
        let version = ("specVersion", "vh-log:1.0");
        Self::start_as(version, at, state, next, extra, key).await
    }

    /// The same, for an extension with its own specification version parameter.
    pub async fn start_as(
        version: (&str, &str),
        at: &str,
        state: Value,
        next: &[&Key],
        extra: Value,
        key: &Key,
    ) -> Log {
        let mut parameters = json!({
            version.0: version.1,
            "scid": "{SCID}",
            "nextKeyHashes": next.iter().map(|k| k.hash()).collect::<Vec<_>>(),
        });
        merge(&mut parameters, extra);
        let preliminary = json!({
            "versionId": key.multikey,
            "versionTime": at,
            "parameters": parameters,
            "state": state,
        });
        let scid = jcs_hash(&preliminary).expect("hashable");
        let text = preliminary.to_string().replace("{SCID}", &scid);
        let mut entry: Value = serde_json::from_str(&text).expect("still JSON");
        entry["versionId"] = json!(scid);
        let id = format!("1-{}", jcs_hash(&entry).expect("hashable"));
        let mut log = Log {
            scid,
            lines: Vec::new(),
            ids: Vec::new(),
        };
        log.finish(entry, id, at, key).await;
        log
    }

    pub async fn append(&mut self, at: &str, state: Value, parameters: Value, key: &Key) {
        let entry = json!({
            "versionId": self.ids.last().expect("has a first entry"),
            "versionTime": at,
            "parameters": parameters,
            "state": state,
        });
        let number = self.ids.len() + 1;
        let id = format!("{number}-{}", jcs_hash(&entry).expect("hashable"));
        self.finish(entry, id, at, key).await;
    }

    async fn finish(&mut self, mut entry: Value, id: String, at: &str, key: &Key) {
        entry["versionId"] = json!(id);
        let proof = key.sign(&entry, at).await;
        entry["proof"] = json!([proof]);
        self.lines.push(entry.to_string());
        self.ids.push(id);
    }

    pub fn jsonl(&self) -> String {
        jsonl(&self.lines)
    }

    /// A copy of the log as it was after `count` entries.
    pub fn first_entries(&self, count: usize) -> Log {
        Log {
            scid: self.scid.clone(),
            lines: self.lines[..count].to_vec(),
            ids: self.ids[..count].to_vec(),
        }
    }

    /// The `versionId` of entry `number`.
    pub fn version_id(&self, number: usize) -> &str {
        &self.ids[number - 1]
    }

    /// A witness proof file approving the first `count` entries.
    pub async fn witness_file(&self, witness: &Key, count: usize) -> String {
        witness_file(&self.ids[..count], witness).await
    }

    /// A witness proof file in which each of these keys approves the newest
    /// entry, and with it every entry before.
    pub async fn approved_by(&self, keys: &[Key]) -> String {
        let id = self.ids.last().expect("has a first entry");
        let mut proofs = Vec::new();
        for key in keys {
            let data = json!({ "versionId": id });
            proofs.push(key.sign(&data, "2025-01-01T00:00:00Z").await);
        }
        format!("{}\n", json!([{ "versionId": id, "proof": proofs }]))
    }
}

async fn witness_file(ids: &[String], witness: &Key) -> String {
    let mut records = Vec::new();
    for id in ids {
        let data = json!({ "versionId": id });
        let proof = witness.sign(&data, "2025-01-01T00:00:00Z").await;
        records.push(json!({ "versionId": id, "proof": [proof] }));
    }
    format!("{}\n", Value::Array(records))
}

pub fn jsonl(lines: &[String]) -> String {
    lines.iter().map(|l| format!("{l}\n")).collect()
}

fn merge(into: &mut Value, extra: Value) {
    if let (Some(into), Value::Object(extra)) = (into.as_object_mut(), extra) {
        into.extend(extra);
    }
}

/// A DID document for a `did:vh` DID, or for the template of one.
pub fn did_document(id: &str, keys: &[&Key], services: &[Value]) -> Value {
    with_services(document(id, keys, Style::Reference), services)
}

/// A did:webvh history being written by `didwebvh-rs`.
pub struct Did {
    state: DIDWebVHState,
    /// The DID document's `service` property, for the next entry.
    pub services: Vec<Value>,
    pub id: String,
}

/// How a key appears in the DID document.
#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Reference,
    Embedded,
}

fn document(id: &str, keys: &[&Key], style: Style) -> Value {
    let methods: Vec<Value> = keys
        .iter()
        .enumerate()
        .map(|(i, key)| {
            json!({
                "id": format!("{id}#key-{}", i + 1),
                "type": "Multikey",
                "controller": id,
                "publicKeyMultibase": key.multikey,
            })
        })
        .collect();
    let mut document = json!({
        "@context": ["https://www.w3.org/ns/did/v1", "https://w3id.org/security/multikey/v1"],
        "id": id,
    });
    match style {
        Style::Reference => {
            document["assertionMethod"] = methods.iter().map(|m| m["id"].clone()).collect();
            document["verificationMethod"] = Value::Array(methods);
        }
        Style::Embedded => document["assertionMethod"] = Value::Array(methods),
    }
    document
}

fn with_services(mut document: Value, services: &[Value]) -> Value {
    if !services.is_empty() {
        document["service"] = json!(services);
    }
    document
}

impl Did {
    pub async fn create(
        at: &str,
        version: Version,
        domain: &str,
        controller: &Key,
        keys: &[&Key],
        style: Style,
        witness: Option<&Key>,
    ) -> Did {
        Self::create_with(
            at,
            version,
            domain,
            controller,
            keys,
            style,
            witness,
            vec![],
        )
        .await
    }

    /// The same, with services in the first DID document.
    #[allow(clippy::too_many_arguments)]
    pub async fn create_with(
        at: &str,
        version: Version,
        domain: &str,
        controller: &Key,
        keys: &[&Key],
        style: Style,
        witness: Option<&Key>,
        services: Vec<Value>,
    ) -> Did {
        let template = format!("did:webvh:{{SCID}}:{domain}");
        let parameters = Parameters {
            method: Some(version),
            update_keys: Some(Arc::new(vec![Multibase::new(controller.multikey.clone())])),
            portable: Some(false),
            witness: witness.map(|w| {
                Arc::new(Witnesses::Value {
                    threshold: 1,
                    witnesses: vec![Witness {
                        id: Multibase::new(format!("did:key:{}", w.multikey)),
                    }],
                })
            }),
            ..Default::default()
        };
        let mut state = DIDWebVHState::default();
        let entry = state
            .create_log_entry(
                Some(system_time(at)),
                &with_services(document(&template, keys, style), &services),
                &parameters,
                &controller.secret,
            )
            .await
            .expect("the DID can be created");
        let id = entry.get_state()["id"].as_str().expect("an id").to_string();
        Did {
            state,
            services,
            id,
        }
    }

    /// Replaces the keys in the DID document. `new_controller` also replaces
    /// the key that may update the DID.
    pub async fn update(
        &mut self,
        at: &str,
        controller: &Key,
        keys: &[&Key],
        new_controller: Option<&Key>,
    ) {
        let mut parameters = self
            .state
            .log_entries()
            .last()
            .expect("has a first entry")
            .validated_parameters
            .clone();
        if let Some(next) = new_controller {
            parameters.update_keys = Some(Arc::new(vec![Multibase::new(next.multikey.clone())]));
        }
        let document = with_services(document(&self.id, keys, Style::Reference), &self.services);
        self.state
            .create_log_entry(
                Some(system_time(at)),
                &document,
                &parameters,
                &controller.secret,
            )
            .await
            .expect("the DID can be updated");
    }

    /// Appends an entry without the library, which rightly refuses to write
    /// some entries that a test needs.
    pub async fn append_by_hand(&self, at: &str, controller: &Key, keys: &[&Key]) -> String {
        let last = &self
            .state
            .log_entries()
            .last()
            .expect("has a first entry")
            .log_entry;
        let mut entry = json!({
            "versionId": last.get_version_id(),
            "versionTime": at,
            "parameters": {},
            "state": document(&self.id, keys, Style::Reference),
        });
        let number = self.state.log_entries().len() + 1;
        entry["versionId"] = json!(format!("{number}-{}", jcs_hash(&entry).expect("hashable")));
        entry["proof"] = json!([controller.sign(&entry, at).await]);
        format!("{}{entry}\n", self.jsonl())
    }

    /// The DID, citing its version `number`. A first entry names it like this.
    pub fn cites(&self, number: usize) -> String {
        let entry = &self.state.log_entries()[number - 1].log_entry;
        format!("{}?versionId={}", self.id, entry.get_version_id())
    }

    /// The `versionId` of the newest entry.
    pub fn version_id(&self) -> String {
        let last = self.state.log_entries().last().expect("has a first entry");
        last.log_entry.get_version_id().to_string()
    }

    pub fn jsonl(&self) -> String {
        let lines: Vec<String> = self
            .state
            .log_entries()
            .iter()
            .map(|e| serde_json::to_string(&e.log_entry).expect("an entry is JSON"))
            .collect();
        jsonl(&lines)
    }

    pub async fn witness_file(&self, witness: &Key, count: usize) -> String {
        let ids: Vec<String> = self.state.log_entries()[..count]
            .iter()
            .map(|e| e.log_entry.get_version_id().to_string())
            .collect();
        witness_file(&ids, witness).await
    }
}

fn system_time(text: &str) -> SystemTime {
    time(text).into()
}
