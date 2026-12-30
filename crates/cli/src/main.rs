//! `vh`: reads local files and prints the answers. It never uses the network.

mod cases;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::SystemTime;

use clap::{Args, Parser, Subcommand, ValueEnum};
use vh_core::check::{CheckInput, Evidence, Want};
use vh_core::policy::{DistrustReplacedKeys, Policies};
use vh_core::time::{self, Time};
use vh_core::vhlog::{self, NoExtension};
use vh_core::{
    AddressInput, AddressReport, Answer, ConfirmedBy, HistoryFiles, Report, check,
    check_and_confirm, check_at_address,
};

#[derive(Parser)]
#[command(
    name = "vh",
    version,
    about = "Check a document copy against saved history files. EXPERIMENTAL."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Answer the five questions about one file. The exit status is 0 for yes,
    /// 1 for no, 3 for can't tell and 2 if the check could not run.
    Check(Box<CheckArgs>),
    /// Check a file as a plain VH Log, with no rules about its state.
    Vhlog {
        history: PathBuf,
        #[arg(long)]
        witness: Option<PathBuf>,
        #[arg(long)]
        now: Option<String>,
    },
    /// Run the test cases in a folder and show expected and actual answers.
    Test {
        /// Folder holding one folder per case.
        #[arg(default_value = "test-cases")]
        dir: PathBuf,
    },
}

#[derive(Args)]
struct CheckArgs {
    /// The copy to check.
    file: PathBuf,
    /// The document history. Default: doc.jsonl beside the file.
    #[arg(long)]
    history: Option<PathBuf>,
    /// Witness proofs for the document history. Default: doc-witness.json.
    #[arg(long)]
    history_witness: Option<PathBuf>,
    /// A DID history. May be repeated. Default: did.jsonl beside the file.
    #[arg(long)]
    did_history: Vec<PathBuf>,
    /// DID witness proofs. May be repeated. Default: did-witness.json.
    #[arg(long)]
    did_witness: Vec<PathBuf>,
    /// The DID's signed list of documents, if the DID names one. May be
    /// repeated. Default: list.jsonl beside the file. Approvals are read from
    /// NAME-witness.json beside each one.
    #[arg(long)]
    list: Vec<PathBuf>,
    /// Folder holding the saved history files, in place of the ones beside the
    /// file: did.jsonl, the DID's list if it names one, and one or more document
    /// histories (NAME.jsonl), each with its approvals (NAME-witness.json).
    #[arg(long, conflicts_with_all = ["history", "history_witness", "did_history", "did_witness", "list"])]
    saved: Option<PathBuf>,
    /// Folder holding what was just fetched from the address the DID gives, with
    /// the same names. The publisher is then a yes only if that address,
    /// approvers or a list confirms this version.
    #[arg(long)]
    at_address: Option<PathBuf>,
    /// Require that, even when the address was not reached.
    #[arg(long)]
    confirm: bool,
    /// The DID you expect. Any other publisher is a no. With it, a file that is
    /// not text can be confirmed too.
    #[arg(long)]
    did: Option<String>,
    /// Another saved copy of the history, to look for forks. May be repeated.
    #[arg(long)]
    other_history: Vec<PathBuf>,
    /// Ask whether this was the version that applied on a date (YYYY-MM-DD).
    #[arg(long, conflicts_with = "want")]
    date: Option<String>,
    /// Ask for "latest" (the default) or a version such as "1.1".
    #[arg(long)]
    want: Option<String>,
    /// The doc-vh: identifier you expect the history to have.
    #[arg(long)]
    log_id: Option<String>,
    /// Default: text/markdown for .md files.
    #[arg(long)]
    media_type: Option<String>,
    /// Treat this as the current time.
    #[arg(long)]
    now: Option<String>,
    /// What to do about a key the DID has since removed. Both are provisional.
    #[arg(long, value_enum, default_value_t = Backdating::Warn)]
    backdating_rule: Backdating,
    /// Print the result as JSON.
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Backdating {
    Warn,
    DistrustReplacedKeys,
}

/// Everything read from disk for one check.
#[derive(Default)]
pub struct Files {
    pub document: Vec<u8>,
    pub media_type: String,
    pub history: Vec<u8>,
    pub history_witness: Option<Vec<u8>>,
    pub did_histories: Vec<Vec<u8>>,
    pub did_witnesses: Vec<Vec<u8>>,
    /// Copies of the DID's list, each with its approvals if it has any.
    pub lists: Vec<(Vec<u8>, Option<Vec<u8>>)>,
    pub other_histories: Vec<Vec<u8>>,
    /// More approvals, from the publisher's address.
    pub approvals: Vec<Vec<u8>>,
}

/// What the reader asks.
pub struct Ask<'a> {
    pub want: Want,
    pub log_id: Option<&'a str>,
    pub did: Option<&'a str>,
    pub now: Time,
    pub confirm: bool,
}

impl Files {
    pub fn check(&self, ask: Ask<'_>, at_address: Option<&Folder>, policies: &Policies) -> Report {
        let input = CheckInput {
            document: &self.document,
            media_type: &self.media_type,
            history: &self.history,
            history_witness: self.history_witness.as_deref(),
            approvals: self.approvals.iter().map(Vec::as_slice).collect(),
            did_histories: self.did_histories.iter().map(Vec::as_slice).collect(),
            did_witnesses: self.did_witnesses.iter().map(Vec::as_slice).collect(),
            lists: self
                .lists
                .iter()
                .map(|(list, approvals)| (list.as_slice(), approvals.as_deref()))
                .collect(),
            want: ask.want,
            log_id: ask.log_id,
            expected_did: ask.did,
            now: ask.now,
            evidence: self
                .other_histories
                .iter()
                .map(|h| Evidence::OtherHistory(h))
                .collect(),
        };
        if ask.confirm {
            check_and_confirm(&input, at_address.map(Folder::files), policies)
        } else {
            check(&input, policies)
        }
    }
}

/// A folder of history files.
#[derive(Default)]
pub struct Folder {
    did_history: Option<Vec<u8>>,
    did_witness: Option<Vec<u8>>,
    /// Each document history, with its approvals if it has any.
    histories: Vec<(Vec<u8>, Option<Vec<u8>>)>,
}

impl Folder {
    /// Reads did.jsonl, did-witness.json, and each other NAME.jsonl with its
    /// NAME-witness.json.
    pub fn load(folder: &Path) -> Result<Self, String> {
        let optional = |name: &str| {
            let path = folder.join(name);
            path.exists().then(|| read(&path)).transpose()
        };
        let mut names: Vec<String> = fs::read_dir(folder)
            .map_err(|e| format!("cannot read {}: {e}", folder.display()))?
            .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
            .filter_map(|name| name.strip_suffix(".jsonl").map(str::to_string))
            .filter(|name| name != "did")
            .collect();
        names.sort();
        Ok(Folder {
            did_history: optional("did.jsonl")?,
            did_witness: optional("did-witness.json")?,
            histories: names
                .iter()
                .map(|name| {
                    Ok((
                        read(&folder.join(format!("{name}.jsonl")))?,
                        optional(&format!("{name}-witness.json"))?,
                    ))
                })
                .collect::<Result<_, String>>()?,
        })
    }

    /// Takes out the history that this document names. If it names none here,
    /// the one that records the document, or else the first.
    fn take_history(&mut self, document: &[u8]) -> Option<(Vec<u8>, Option<Vec<u8>>)> {
        let index = vh_core::docvh::choose(document, self.histories.iter().map(|(h, _)| &h[..]))?;
        Some(self.histories.remove(index))
    }

    fn files(&self) -> HistoryFiles<'_> {
        HistoryFiles {
            did_histories: self.did_history.iter().map(Vec::as_slice).collect(),
            did_witnesses: self.did_witness.iter().map(Vec::as_slice).collect(),
            histories: self
                .histories
                .iter()
                .map(|(log, approvals)| (log.as_slice(), approvals.as_deref()))
                .collect(),
        }
    }
}

pub fn check_address(
    document: &[u8],
    media_type: &str,
    did: Option<&str>,
    at_address: Option<&Folder>,
    held: Option<&Folder>,
    now: Time,
) -> AddressReport {
    check_at_address(
        &AddressInput {
            document,
            media_type,
            expected_did: did,
            at_address: at_address.map(Folder::files),
            held: held.map(Folder::files),
            now,
        },
        &Policies::default(),
    )
}

pub fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

/// A list of documents, with its approvals from NAME-witness.json if there.
pub fn read_list(path: &Path) -> Result<(Vec<u8>, Option<Vec<u8>>), String> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let approvals = path.with_file_name(format!("{stem}-witness.json"));
    let approvals = approvals.exists().then(|| read(&approvals)).transpose()?;
    Ok((read(path)?, approvals))
}

pub fn media_type_for(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("md" | "markdown") => "text/markdown",
        _ => "application/octet-stream",
    }
}

pub fn want_from(want: Option<&str>, date: Option<&str>) -> Result<Want, String> {
    match (date, want) {
        (Some(date), _) => time::parse_reader_date(date)
            .map(Want::AppliedOn)
            .ok_or_else(|| format!("'{date}' is not a date (YYYY-MM-DD)")),
        (None, None | Some("latest")) => Ok(Want::Latest),
        (None, Some(version)) => Ok(Want::Version(version.to_string())),
    }
}

pub fn now_from(text: Option<&str>) -> Result<Time, String> {
    match text {
        Some(text) => {
            time::parse_reader_date(text).ok_or_else(|| format!("'{text}' is not a time"))
        }
        None => Ok(Time::from(SystemTime::now())),
    }
}

fn run_check(args: CheckArgs) -> Result<ExitCode, String> {
    let folder = args.file.parent().unwrap_or(Path::new("")).to_path_buf();
    let at_address = args.at_address.as_deref().map(Folder::load).transpose()?;
    let document = read(&args.file)?;
    let mut files = match &args.saved {
        Some(saved) => from_folder(Folder::load(saved)?, &document)?,
        None => beside(&args, &folder, at_address.is_some())?,
    };
    files.media_type = args
        .media_type
        .clone()
        .unwrap_or_else(|| media_type_for(&args.file).to_string());
    if let Some(address) = args.at_address.as_deref() {
        // What the address returned can fill gaps in what was saved, and shows
        // changes to the DID and its list since.
        let mut site = from_folder(Folder::load(address)?, &document)?;
        if files.history.is_empty() {
            files.history = site.history;
            files.history_witness = site.history_witness;
        } else {
            files.approvals.extend(site.history_witness);
        }
        files.did_histories.append(&mut site.did_histories);
        files.did_witnesses.append(&mut site.did_witnesses);
        files.lists.append(&mut site.lists);
    }
    files.document = document;
    files.other_histories = read_all(&args.other_history)?;

    let mut policies = Policies::default();
    if matches!(args.backdating_rule, Backdating::DistrustReplacedKeys) {
        policies.backdating = Box::new(DistrustReplacedKeys);
    }
    let want = want_from(args.want.as_deref(), args.date.as_deref())?;
    let exact = !matches!(want, Want::Latest);
    let confirm = args.confirm || at_address.is_some();
    let ask = Ask {
        want,
        log_id: args.log_id.as_deref(),
        did: args.did.as_deref(),
        now: now_from(args.now.as_deref())?,
        confirm,
    };
    let report = files.check(ask, at_address.as_ref(), &policies);

    if args.json {
        let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        println!("{json}");
    } else {
        print_report(&report, confirm);
    }
    Ok(match report.overall(exact) {
        Answer::Yes => ExitCode::SUCCESS,
        Answer::No => ExitCode::FAILURE,
        Answer::CantTell => ExitCode::from(3),
    })
}

fn read_all(paths: &[PathBuf]) -> Result<Vec<Vec<u8>>, String> {
    paths.iter().map(|p| read(p)).collect()
}

/// The files named on the command line, or else the ones beside the document.
/// `optional`: the document's history may be missing.
fn beside(args: &CheckArgs, folder: &Path, optional: bool) -> Result<Files, String> {
    let beside = |name: &str| Some(folder.join(name)).filter(|p| p.exists());
    let or_beside = |given: &[PathBuf], name: &str| {
        if given.is_empty() {
            beside(name).into_iter().collect()
        } else {
            given.to_vec()
        }
    };
    let history = match &args.history {
        Some(path) => read(path)?,
        None => match beside("doc.jsonl") {
            None if optional => Vec::new(),
            _ => read(&folder.join("doc.jsonl"))?,
        },
    };
    let witness = args.history_witness.clone();
    Ok(Files {
        history,
        history_witness: witness
            .or_else(|| beside("doc-witness.json"))
            .map(|p| read(&p))
            .transpose()?,
        did_histories: read_all(&or_beside(&args.did_history, "did.jsonl"))?,
        did_witnesses: read_all(&or_beside(&args.did_witness, "did-witness.json"))?,
        lists: or_beside(&args.list, "list.jsonl")
            .iter()
            .map(|path| read_list(path))
            .collect::<Result<_, _>>()?,
        ..Files::default()
    })
}

/// The files in one folder. Those that are not the document's history may be
/// the DID's list.
fn from_folder(mut folder: Folder, document: &[u8]) -> Result<Files, String> {
    let (history, history_witness) = folder.take_history(document).unwrap_or_default();
    Ok(Files {
        history,
        history_witness,
        did_histories: folder.did_history.into_iter().collect(),
        did_witnesses: folder.did_witness.into_iter().collect(),
        lists: folder.histories,
        ..Files::default()
    })
}

fn print_report(report: &Report, confirm: bool) {
    let q = &report.questions;
    println!("EXPERIMENTAL. Do not rely on this for real decisions.\n");
    for (question, finding) in [
        (
            "1. What is it? Is it a true copy of a recorded version?",
            &q.what,
        ),
        ("2. Is it the version you asked for?", &q.version),
        ("3. Which DID published it?", &q.publisher),
        (
            "4. Is every change shown with the DID that signed it?",
            &q.changes,
        ),
        (
            "5. Can this be checked from saved files alone?",
            &q.saved_files,
        ),
    ] {
        println!("{question}");
        // A "yes" about the publisher must never be read without its limit.
        let limit = if std::ptr::eq(finding, &q.publisher)
            && finding.answer == Answer::Yes
            && report.confirmed_by.is_empty()
        {
            " (signing time NOT confirmed)"
        } else {
            ""
        };
        println!("   {}{limit}: {}\n", finding.answer, finding.reason);
    }
    if let Some(copy) = &report.copy {
        println!(
            "This copy: version {} (now {}), recorded {}.",
            copy.version, copy.status, copy.recorded_at
        );
    }
    if let Some(did) = &report.publisher_did {
        println!("Publisher DID: {did}");
        let by: Vec<&str> = report
            .confirmed_by
            .iter()
            .map(|by| match by {
                ConfirmedBy::Address => "its own address",
                ConfirmedBy::Approvers => "the approvers it names",
                ConfirmedBy::List => "its list, which records this version",
            })
            .collect();
        if by.is_empty() {
            println!("Confirmed by: nothing beyond the signing keys");
        } else {
            println!("Confirmed by: {}", by.join(", and "));
        }
    }
    if let Some(count) = &report.approvals {
        println!(
            "Approvals: {} given, {} needed. The DID names the approvers.",
            count.given, count.needed
        );
    }
    for (name, entry) in [("DID", &report.did_entry), ("list", &report.list_entry)] {
        if let Some(entry) = entry {
            println!(
                "Newest {name} entry used: {}, dated {}. A later one could change the answers.",
                entry.version_id, entry.time
            );
        }
    }
    if let Some(list) = &report.document_list {
        println!("Its list of documents: {list}");
    }
    if !report.changes.is_empty() {
        println!("\nChanges, by the history's own dates:");
        for change in &report.changes {
            let did = change.did.as_deref().unwrap_or("(no DID named)");
            println!("  {}. {}  {}", change.log_entry, change.time, change.what);
            println!("     signed for {did}");
            let link = if report.document_list.is_some() {
                "document on that DID's list"
            } else {
                "key listed by that DID then"
            };
            println!("     {link}: {}", change.did_listed_key);
        }
    }
    if !report.warnings.is_empty() {
        println!("\nWarnings:");
        for warning in &report.warnings {
            println!("  - [{}] {}", warning.code, warning.message);
        }
    }
    if confirm {
        println!(
            "\nThis tool does not fetch anything. It trusts that you fetched the files just now."
        );
    }
    println!("\nThis does not say who is behind a DID, or that the document is true.");
}

fn run_vhlog(history: &Path, witness: Option<&Path>, now: Option<&str>) -> Result<bool, String> {
    let witness = witness.map(read).transpose()?;
    match vhlog::verify(
        &read(history)?,
        witness.as_deref(),
        &NoExtension,
        now_from(now)?,
    ) {
        Ok(log) => {
            println!("{} entries verify. SCID {}", log.entries.len(), log.scid);
            for name in &log.ignored_parameters {
                println!("Ignored a parameter this check does not know: {name}");
            }
            if let Some(failure) = &log.failure {
                println!("Broken from {failure}");
            }
            Ok(log.failure.is_none())
        }
        Err(failure) => {
            println!("Not a valid log. {failure}");
            Ok(false)
        }
    }
}

fn main() -> ExitCode {
    let status = |ok| {
        if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    };
    let result = match Cli::parse().command {
        Command::Check(args) => run_check(*args),
        Command::Vhlog {
            history,
            witness,
            now,
        } => run_vhlog(&history, witness.as_deref(), now.as_deref()).map(status),
        Command::Test { dir } => cases::run(&dir).map(status),
    };
    result.unwrap_or_else(|message| {
        eprintln!("vh: {message}");
        ExitCode::from(2)
    })
}
