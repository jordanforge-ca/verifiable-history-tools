use std::path::Path;
use std::process::Command;

#[test]
fn every_test_case_gives_its_expected_answer() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new(env!("CARGO_BIN_EXE_vh"))
        .args(["test", "test-cases"])
        .current_dir(root)
        .output()
        .expect("vh runs");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(text.contains(" 0 failed"), "{text}");
}
