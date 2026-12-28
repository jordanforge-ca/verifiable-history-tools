//! Keys, hashes and proof checking. Signatures are checked by
//! `affinidi-data-integrity`; keys are decoded by its `did:key` reader.

use affinidi_data_integrity::{DataIntegrityProof, VerifyOptions, did_vm::resolve_did_key};
use affinidi_encoding::{Codec, encode_multikey_canonical};
use affinidi_secrets_resolver::secrets::KeyType;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// A public key that VH Log permits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicKey {
    /// The one multikey string for this key.
    pub multikey: String,
    pub bytes: Vec<u8>,
    pub algorithm: Algorithm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    Ed25519,
    MlDsa44,
    MlDsa65,
}

impl Algorithm {
    pub fn is_post_quantum(self) -> bool {
        !matches!(self, Algorithm::Ed25519)
    }

    pub fn cryptosuite(self) -> &'static str {
        match self {
            Algorithm::Ed25519 => "eddsa-jcs-2022",
            Algorithm::MlDsa44 => "mldsa44-jcs-2024",
            Algorithm::MlDsa65 => "mldsa65-jcs-2024",
        }
    }
}

/// Reads a multikey, refusing any encoding other than the one VH Log defines
/// for its key type (`z` for Ed25519, `u` for ML-DSA).
pub fn key_from_multikey(multikey: &str) -> Result<PublicKey, String> {
    let resolved = resolve_did_key(&format!("did:key:{multikey}"))
        .map_err(|e| format!("not a usable public key: {e}"))?;
    let (algorithm, codec) = match resolved.key_type {
        KeyType::Ed25519 => (Algorithm::Ed25519, Codec::Ed25519Pub),
        KeyType::MlDsa44 => (Algorithm::MlDsa44, Codec::MlDsa44Pub),
        KeyType::MlDsa65 => (Algorithm::MlDsa65, Codec::MlDsa65Pub),
        other => return Err(format!("key type {other:?} is not permitted")),
    };
    let canonical = encode_multikey_canonical(codec.to_u64(), &resolved.public_key_bytes);
    if canonical != multikey {
        return Err("the key is not written in the encoding its type requires".into());
    }
    Ok(PublicKey {
        multikey: canonical,
        bytes: resolved.public_key_bytes,
        algorithm,
    })
}

/// Reads the key named by a proof. The key comes from the part before `#`;
/// the part after it must be the one `did:key` defines for that key type.
pub fn key_from_verification_method(method: &str) -> Result<PublicKey, String> {
    let (did, fragment) = method
        .split_once('#')
        .ok_or("verificationMethod has no '#' part")?;
    let multikey = did
        .strip_prefix("did:key:")
        .ok_or("verificationMethod is not a did:key")?;
    let key = key_from_multikey(multikey)?;
    let expected = if key.algorithm.is_post_quantum() {
        "vm"
    } else {
        multikey
    };
    if fragment != expected {
        return Err("verificationMethod has the wrong part after '#'".into());
    }
    Ok(key)
}

/// Checks one Data Integrity proof over `data` and returns the signing key.
pub fn verify_proof(proof: &Value, data: &Value) -> Result<PublicKey, String> {
    let proof: DataIntegrityProof =
        serde_json::from_value(proof.clone()).map_err(|e| format!("proof cannot be read: {e}"))?;
    if proof.type_ != "DataIntegrityProof" {
        return Err("proof type is not DataIntegrityProof".into());
    }
    if proof.proof_purpose != "assertionMethod" {
        return Err("proofPurpose is not assertionMethod".into());
    }
    let key = key_from_verification_method(&proof.verification_method)?;
    let suite = serde_json::to_value(proof.cryptosuite).map_err(|e| e.to_string())?;
    if suite.as_str() != Some(key.algorithm.cryptosuite()) {
        return Err("cryptosuite is not permitted for this key type".into());
    }
    proof
        .verify_with_public_key(data, &key.bytes, VerifyOptions::new())
        .map_err(|e| format!("signature does not verify: {e}"))?;
    Ok(key)
}

/// base58btc(multihash(data, SHA-256)), the only hash `vh-log:1.0` permits.
pub fn multihash(data: &[u8]) -> String {
    let mut bytes = vec![0x12, 0x20];
    bytes.extend_from_slice(&Sha256::digest(data));
    bs58::encode(bytes).into_string()
}

pub fn is_sha256_multihash(text: &str) -> bool {
    bs58::decode(text)
        .into_vec()
        .is_ok_and(|b| b.len() == 34 && b[0] == 0x12 && b[1] == 0x20)
}

/// The hash of the canonical (RFC 8785) form of a JSON value.
pub fn jcs_hash(value: &Value) -> Result<String, String> {
    let bytes = serde_json_canonicalizer::to_vec(value).map_err(|e| e.to_string())?;
    Ok(multihash(&bytes))
}
