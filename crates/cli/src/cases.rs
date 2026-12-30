//! Runs `test-cases/`. The format is described in `test-cases/README.md`.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;
use vh_core::policy::Policies;
use vh_core::vhlog::{self, NoExtension};

use crate::{
    Ask, Files, Folder, check_address, media_type_for, now_from, read, read_list, want_from,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Case {
    title: String,
    description: String,
    kind: Kind,
    status: Status,
    open_question: Option<String>,
    inputs: Inputs,
    expected: serde_json::Map<String, Value>,
    #[serde(default)]
    warnings: Vec<String>,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Check,
    Address,
    Vhlog,
}

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum Status {
    MustPass,
    Open,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Inputs {
    document: Option<String>,
    media_type: Option<String>,
    history: Option<String>,
    history_witness: Option<String>,
    #[serde(default)]
    did_histories: Vec<String>,
    #[serde(default)]
    did_witnesses: Vec<String>,
    #[serde(default)]
    other_histories: Vec<String>,
    #[serde(default)]
    lists: Vec<String>,
    date: Option<String>,
    want: Option<String>,
    log_id: Option<String>,
    did: Option<String>,
    at_address: Option<String>,
    held: Option<String>,
    now: String,
}

/// One line of the comparison: a name, the expected value and the actual one.
type Row = (String, String, String);

struct Outcome {
    rows: Vec<Row>,
    missing_warnings: Vec<String>,
    warnings: Vec<String>,
}

pub fn run(dir: &Path) -> Result<bool, String> {
    let mut folders: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    folders.sort();
    if folders.is_empty() {
        return Err(format!("no test cases in {}", dir.display()));
    }

    println!(
        "EXPERIMENTAL. {} test cases from {}\n",
        folders.len(),
        dir.display()
    );
    let (mut passed, mut failed) = (0, 0);
    let mut open = Vec::new();
    for folder in &folders {
        let name = folder
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let case: Case = serde_json::from_slice(&read(&folder.join("expected.json"))?)
            .map_err(|e| format!("{name}/expected.json: {e}"))?;
        let outcome = run_case(folder, &case).map_err(|e| format!("{name}: {e}"))?;
        let matches = outcome.rows.iter().all(|(_, e, a)| e == a);
        let warned = outcome.missing_warnings.is_empty();
        let label = match (&case.status, matches, warned) {
            (Status::MustPass, true, true) => {
                passed += 1;
                "PASS"
            }
            (Status::Open, false, true) => {
                open.push(name.clone());
                "OPEN"
            }
            // An open case that starts matching needs a person to look at it.
            _ => {
                failed += 1;
                "FAIL"
            }
        };
        println!("{label}  {name}");
        println!("      {}", case.title);
        println!("      {}", case.description);
        println!("      {:<14}{:<22}actual", "", "expected");
        for (row, expected, actual) in &outcome.rows {
            let mark = if expected == actual {
                ""
            } else {
                "   <-- differs"
            };
            println!("      {row:<14}{expected:<22}{actual}{mark}");
        }
        if !outcome.warnings.is_empty() {
            println!("      warnings: {}", outcome.warnings.join(", "));
        }
        for code in &outcome.missing_warnings {
            println!("      MISSING WARNING: {code}");
        }
        if case.status == Status::Open {
            let question = case.open_question.as_deref().unwrap_or("?");
            println!("      Not solved. See OPEN-QUESTIONS.md, {question}.");
            if matches {
                println!("      This open case now matches. Review it before changing its status.");
            }
        }
        println!();
    }
    println!(
        "{passed} passed, {} open (not solved), {failed} failed",
        open.len()
    );
    for name in &open {
        println!("  OPEN: {name}");
    }
    Ok(failed == 0)
}

fn run_case(folder: &Path, case: &Case) -> Result<Outcome, String> {
    let inputs = &case.inputs;
    let file = |name: &String| read(&folder.join(name));
    let files = |names: &[String]| names.iter().map(file).collect::<Result<Vec<_>, _>>();
    let now = now_from(Some(&inputs.now))?;
    let witness = inputs.history_witness.as_ref().map(file).transpose()?;

    let history = || file(inputs.history.as_ref().ok_or("no history named")?);

    let (actual, warnings) = if case.kind == Kind::Address {
        let document = inputs.document.as_ref().ok_or("no document named")?;
        let load = |name: &Option<String>| {
            let path = name.as_ref().map(|name| folder.join(name));
            path.map(|path| Folder::load(&path)).transpose()
        };
        let (at_address, held) = (load(&inputs.at_address)?, load(&inputs.held)?);
        let report = check_address(
            &file(document)?,
            media_type_for(Path::new(document)),
            inputs.did.as_deref(),
            at_address.as_ref(),
            held.as_ref(),
            now,
        );
        let mut actual = serde_json::Map::new();
        let json = serde_json::to_value(&report).map_err(|e| e.to_string())?;
        actual.insert("publisher".into(), json["publisher"]["answer"].clone());
        actual.insert("newest".into(), json["newest"]["answer"].clone());
        actual.insert("copyVersion".into(), json["copyVersion"].clone());
        actual.insert("confirmedBy".into(), confirmed_by(&json)?.into());
        actual.insert("approvals".into(), json["approvals"]["given"].clone());
        let warnings = report.warnings.iter().map(|w| w.code.to_string()).collect();
        (actual, warnings)
    } else if case.kind == Kind::Vhlog {
        let result = vhlog::verify(&history()?, witness.as_deref(), &NoExtension, now);
        let mut actual = serde_json::Map::new();
        match result {
            Ok(log) => {
                actual.insert("valid".into(), log.failure.is_none().into());
                actual.insert("entries".into(), log.entries.len().into());
                if let Some(last) = log.entries.last() {
                    actual.insert("lastVersionId".into(), last.version_id.clone().into());
                }
            }
            Err(_) => {
                actual.insert("valid".into(), false.into());
                actual.insert("entries".into(), 0.into());
            }
        }
        (actual, Vec::new())
    } else {
        let document = inputs.document.as_ref().ok_or("no document named")?;
        let loaded = Files {
            document: file(document)?,
            media_type: inputs
                .media_type
                .clone()
                .unwrap_or_else(|| media_type_for(Path::new(document)).to_string()),
            history: history()?,
            history_witness: witness,
            did_histories: files(&inputs.did_histories)?,
            did_witnesses: files(&inputs.did_witnesses)?,
            other_histories: files(&inputs.other_histories)?,
            lists: inputs
                .lists
                .iter()
                .map(|name| read_list(&folder.join(name)))
                .collect::<Result<_, _>>()?,
            approvals: Vec::new(),
        };
        let want = want_from(inputs.want.as_deref(), inputs.date.as_deref())?;
        let ask = Ask {
            want,
            log_id: inputs.log_id.as_deref(),
            did: inputs.did.as_deref(),
            now,
            confirm: false,
        };
        let report = loaded.check(ask, None, &Policies::default());
        let json = serde_json::to_value(&report).map_err(|e| e.to_string())?;
        let mut actual = serde_json::Map::new();
        for (name, finding) in json["questions"].as_object().ok_or("no questions")? {
            actual.insert(name.clone(), finding["answer"].clone());
        }
        actual.insert("copyVersion".into(), json["copy"]["version"].clone());
        actual.insert("publisherDid".into(), json["publisherDid"].clone());
        actual.insert("recordedByList".into(), json["recordedByList"].clone());
        actual.insert("confirmedBy".into(), confirmed_by(&json)?.into());
        actual.insert("approvals".into(), json["approvals"]["given"].clone());
        let warnings = report.warnings.iter().map(|w| w.code.to_string()).collect();
        (actual, warnings)
    };

    let order = [
        "what",
        "version",
        "publisher",
        "changes",
        "savedFiles",
        "newest",
        "confirmedBy",
        "approvals",
        "copyVersion",
        "publisherDid",
        "recordedByList",
        "valid",
        "entries",
        "lastVersionId",
    ];
    if let Some(unknown) = case.expected.keys().find(|k| !order.contains(&k.as_str())) {
        return Err(format!("expected.json has an unknown key '{unknown}'"));
    }
    if case.kind == Kind::Check && !order[..5].iter().all(|q| case.expected.contains_key(*q)) {
        return Err("expected.json must give all five answers".into());
    }
    if case.kind == Kind::Address
        && !["publisher", "newest"]
            .iter()
            .all(|q| case.expected.contains_key(*q))
    {
        return Err("expected.json must give both answers".into());
    }
    let show = |value: Option<&Value>| match value {
        Some(Value::String(s)) => short(s),
        Some(Value::Null) | None => "none".to_string(),
        Some(other) => other.to_string(),
    };
    let rows = order
        .iter()
        .filter(|name| case.expected.contains_key(**name))
        .map(|name| {
            (
                name.to_string(),
                show(case.expected.get(*name)),
                show(actual.get(*name)),
            )
        })
        .collect();
    let missing_warnings = case
        .warnings
        .iter()
        .filter(|w| !warnings.contains(w))
        .cloned()
        .collect();
    Ok(Outcome {
        rows,
        missing_warnings,
        warnings,
    })
}

fn confirmed_by(report: &Value) -> Result<String, String> {
    let all = report["confirmedBy"].as_array().ok_or("no confirmedBy")?;
    let names: Vec<&str> = all.iter().filter_map(Value::as_str).collect();
    Ok(names.join(", "))
}

fn short(value: &str) -> String {
    match value {
        "cant_tell" => "can't tell".to_string(),
        v if v.starts_with("did:") || v.len() > 30 => {
            let head: String = v.chars().take(8).collect();
            let tail: String = v
                .chars()
                .skip(v.chars().count().saturating_sub(11))
                .collect();
            format!("{head}…{tail}")
        }
        v => v.to_string(),
    }
}
