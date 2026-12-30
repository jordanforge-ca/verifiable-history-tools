//! `vh check` as a person runs it: which files it finds, and its exit status.

use std::path::Path;
use std::process::{Command, Output};

const NOW: [&str; 2] = ["--now", "2026-12-01T00:00:00Z"];

fn vh(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_vh"))
        .arg("check")
        .args(args)
        .args(NOW)
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .output()
        .expect("vh runs")
}

fn status(args: &[&str]) -> i32 {
    let output = vh(args);
    output.status.code().unwrap_or_else(|| {
        panic!("{}", String::from_utf8_lossy(&output.stderr));
    })
}

const YES: i32 = 0;
const NO: i32 = 1;
const ERROR: i32 = 2;
const CANT_TELL: i32 = 3;

#[test]
fn the_exit_status_gives_the_answer() {
    let genuine = "test-cases/01-current-version/document.md";
    assert_eq!(status(&[genuine]), YES);
    assert_eq!(status(&[genuine, "--want", "2.0"]), YES);
    assert_eq!(status(&[genuine, "--want", "1.0"]), NO);
    assert_eq!(status(&[genuine, "--did", "did:web:other.example"]), NO);
    let uncited = "test-cases/54-first-entry-cites-no-did-version/document.md";
    assert_eq!(status(&[uncited]), CANT_TELL);
    assert_eq!(status(&["test-cases/no-such-file.md"]), ERROR);
}

#[test]
fn a_missing_approval_is_never_a_yes() {
    let folder = "test-cases/55-approval-missing";
    assert_eq!(status(&[&format!("{folder}/document.md")]), CANT_TELL);
    let folder = "test-cases/56-approval-given";
    assert_eq!(status(&[&format!("{folder}/document.md")]), YES);
}

#[test]
fn the_address_confirms_a_genuine_file_and_not_a_false_one() {
    let at = |case: &str| {
        let file = format!("{case}/document.md");
        status(&[&file, "--at-address", &format!("{case}/address")])
    };
    assert_eq!(at("address-cases/01-newest-version"), YES);
    assert_eq!(at("list-cases/20-newest-version-at-the-address"), YES);
    assert_eq!(
        at("list-cases/24-website-and-used-key-after-the-list-records"),
        NO
    );
}

#[test]
fn saved_files_can_be_in_one_folder_with_a_list() {
    let case = "list-cases/21-recorded-version-address-not-reached";
    let file = format!("{case}/document.md");
    let saved = format!("{case}/carried");
    let args = [&file, "--saved", &saved, "--want", "2.0", "--confirm"];
    assert_eq!(status(&args), YES);

    let case = "list-cases/22-unrecorded-version-address-not-reached";
    let file = format!("{case}/document.md");
    let saved = format!("{case}/carried");
    assert_eq!(status(&[&file, "--saved", &saved]), YES);
    assert_eq!(status(&[&file, "--saved", &saved, "--confirm"]), CANT_TELL);
}

#[test]
fn a_file_that_is_not_text_needs_the_expected_did() {
    let file = "test-cases/53-picture-with-expected-did/label.svg";
    let did = "did:webvh:";
    let text = String::from_utf8(vh(&[file]).stdout).expect("text");
    let found = text.lines().find_map(|l| l.strip_prefix("Publisher DID: "));
    let found = found.expect("a publisher");
    assert!(found.starts_with(did));
    assert_eq!(status(&[file, "--did", found]), YES);
}
