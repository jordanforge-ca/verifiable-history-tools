//! Tests of VH Log rules that no test case covers. They live here because
//! they need signed logs.

use serde_json::{Value, json};
use vh_core::docvh::DocVh;
use vh_core::vhlog::{self, NoExtension};

use crate::sign::{Key, Log, jsonl, time};

const NOW: &str = "2026-12-01T00:00:00Z";

fn state(n: u32) -> Value {
    json!({ "version": format!("{n}.0"), "status": "final" })
}

fn verify(log: &str) -> Result<vhlog::Log, vhlog::Failure> {
    vhlog::verify(log.as_bytes(), None, &DocVh, time(NOW))
}

fn keys() -> [Key; 3] {
    ["a", "b", "c"].map(|l| Key::ml_dsa(&format!("rule test {l}")))
}

async fn start(extra: Value, k: &[Key; 3]) -> Log {
    Log::start("2025-01-01T00:00:00Z", state(1), &[&k[1]], extra, &k[0]).await
}

/// The reason the second entry is refused.
async fn second(at: &str, state: Value, parameters: Value, key: usize) -> String {
    let k = keys();
    let mut log = start(json!({}), &k).await;
    log.append(at, state, parameters, &k[key]).await;
    let verified = verify(&log.jsonl()).expect("the first entry is valid");
    assert_eq!(verified.entries.len(), 1);
    verified.failure.expect("the second entry fails").reason
}

const LATER: &str = "2025-02-01T00:00:00Z";

#[tokio::test]
async fn entries_that_break_a_rule_are_refused() {
    let k = keys();
    for (reason, expected) in [
        (
            second(LATER, state(2), json!({}), 2).await,
            "not authorized",
        ),
        (
            second("2025-01-01T00:00:00Z", state(2), json!({}), 1).await,
            "not later",
        ),
        (
            second("2027-01-01T00:00:00Z", state(2), json!({}), 1).await,
            "in the future",
        ),
        (
            second(
                LATER,
                state(2),
                json!({ "nextKeyHashes": [k[0].hash()] }),
                1,
            )
            .await,
            "already signed",
        ),
        (
            second(
                LATER,
                state(2),
                json!({ "nextKeyHashes": [k[1].hash()] }),
                1,
            )
            .await,
            "already signed",
        ),
        (
            second(LATER, state(2), json!({ "surprise": true }), 1).await,
            "not defined",
        ),
        (
            second(LATER, state(2), json!({ "ttl": null }), 1).await,
            "bad value",
        ),
        (
            second(LATER, state(2), json!({ "scid": "x" }), 1).await,
            "after the first",
        ),
        (
            second(LATER, json!({ "version": "2.0" }), json!({}), 1).await,
            "no 'status'",
        ),
    ] {
        assert!(reason.contains(expected), "{reason} / {expected}");
    }
}

#[tokio::test]
async fn nothing_follows_deactivation() {
    let k = keys();
    let mut log = start(json!({}), &k).await;
    log.append(LATER, state(2), json!({ "deactivated": true }), &k[1])
        .await;
    assert!(verify(&log.jsonl()).unwrap().deactivated);
    log.append("2025-03-01T00:00:00Z", state(3), json!({}), &k[1])
        .await;
    let verified = verify(&log.jsonl()).unwrap();
    assert_eq!(verified.entries.len(), 2);
    assert!(verified.failure.unwrap().reason.contains("deactivated"));
}

#[tokio::test]
async fn a_missed_heartbeat_closes_the_log() {
    let k = keys();
    let mut log = start(json!({ "heartbeat": "P1M" }), &k).await;
    let on_time = vhlog::verify(
        log.jsonl().as_bytes(),
        None,
        &DocVh,
        time("2025-01-20T00:00:00Z"),
    )
    .unwrap();
    assert!(!on_time.deactivated);
    assert!(verify(&log.jsonl()).unwrap().deactivated);

    log.append("2025-05-01T00:00:00Z", state(2), json!({}), &k[1])
        .await;
    let verified = verify(&log.jsonl()).unwrap();
    assert!(verified.heartbeat_missed);
    assert_eq!((verified.entries.len(), verified.unread), (1, 1));
}

#[tokio::test]
async fn the_first_entry_cannot_be_signed_again_by_another_key() {
    let k = keys();
    let log = start(json!({}), &k).await;
    let mut entry: Value = serde_json::from_str(&log.lines[0]).unwrap();
    entry.as_object_mut().unwrap().remove("proof");
    entry["proof"] = json!([k[2].sign(&entry, "2025-01-01T00:00:00Z").await]);
    let failure = verify(&jsonl(&[entry.to_string()])).unwrap_err();
    assert!(failure.reason.contains("SCID"), "{}", failure.reason);
}

#[tokio::test]
async fn an_unknown_specification_version_is_not_supported() {
    let k = keys();
    let log = start(json!({ "specVersion": "vh-log:9.0" }), &k).await;
    assert!(verify(&log.jsonl()).unwrap_err().unsupported);
}

#[tokio::test]
async fn plain_vh_log_ignores_unknown_parameters_and_says_so() {
    let k = keys();
    let log = start(json!({ "docThing": 1 }), &k).await;
    assert!(verify(&log.jsonl()).is_err());
    let plain = vhlog::verify(log.jsonl().as_bytes(), None, &NoExtension, time(NOW)).unwrap();
    assert!(plain.ignored_parameters.contains("docThing"));
}

#[tokio::test]
async fn garbage_is_refused_without_panicking() {
    for input in [
        "",
        "\n",
        "null",
        "[]",
        "{}",
        "\u{feff}{}",
        "{\"parameters\":{}}",
    ] {
        assert!(verify(input).is_err(), "{input:?}");
    }
}
