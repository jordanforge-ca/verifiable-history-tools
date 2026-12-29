//! `vh`: reads local files and prints the answers. It never uses the network.

mod cases;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::SystemTime;

use clap::{Args, Parser, Subcommand, ValueEnum};
use vh_core::check::{CheckInput, Evidence, Want};
use vh_core::policy::{DistrustReplacedKeys, Policies};
use vh_core::report::{Finding, Warning};
use vh_core::time::{self, Time};
use vh_core::vhlog::{self, NoExtension};
use vh_core::{AddressInput, AddressReport, Answer, HistoryFiles, Report, check, check_at_address};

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
    /// Answer the five questions about one file.
    Check(CheckArgs),
    /// Check a file at its publisher's address, and its approvals if the DID
    /// names approvers.
    Address(AddressArgs),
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

#[derive(Args)]
struct AddressArgs {
    /// The copy to check. Its text names its DID and its history.
    file: PathBuf,
    /// Folder holding what was just fetched from the publisher's address:
    /// did.jsonl, the DID's list if it names one, and one or more document
    /// histories (NAME.jsonl), each with
    /// its approvals (NAME-witness.json) if it has any. Leave it out if the
    /// address could not be reached.
    #[arg(long)]
    at_address: Option<PathBuf>,
    /// Folder holding files you already have, named the same way. They count
    /// only if the DID names approvers and enough of them approved, or if the
    /// DID's list records this version. A DID
    /// history here can also show that the one at the address is out of date.
    #[arg(long)]
    held: Option<PathBuf>,
    /// Default: text/markdown for .md files.
    #[arg(long)]
    media_type: Option<String>,
    /// Treat this as the current time.
    #[arg(long)]
    now: Option<String>,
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
}

impl Files {
    pub fn check(
        &self,
        want: Want,
        log_id: Option<&str>,
        now: Time,
        policies: &Policies,
    ) -> Report {
        check(
            &CheckInput {
                document: &self.document,
                media_type: &self.media_type,
                history: &self.history,
                history_witness: self.history_witness.as_deref(),
                did_histories: self.did_histories.iter().map(Vec::as_slice).collect(),
                did_witnesses: self.did_witnesses.iter().map(Vec::as_slice).collect(),
                lists: self
                    .lists
                    .iter()
                    .map(|(list, approvals)| (list.as_slice(), approvals.as_deref()))
                    .collect(),
                want,
                log_id,
                now,
                evidence: self
                    .other_histories
                    .iter()
                    .map(|h| Evidence::OtherHistory(h))
                    .collect(),
            },
            policies,
        )
    }
}

/// A folder of history files.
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

    fn files(&self) -> HistoryFiles<'_> {
        HistoryFiles {
            did_history: self.did_history.as_deref(),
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
    at_address: Option<&Folder>,
    held: Option<&Folder>,
    now: Time,
) -> AddressReport {
    check_at_address(
        &AddressInput {
            document,
            media_type,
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

fn run_check(args: CheckArgs) -> Result<(), String> {
    let folder = args.file.parent().unwrap_or(Path::new("")).to_path_buf();
    let beside = |name: &str| Some(folder.join(name)).filter(|p| p.exists());
    let read_all = |paths: &[PathBuf]| paths.iter().map(|p| read(p)).collect::<Result<_, _>>();
    let or_beside = |given: Vec<PathBuf>, name: &str| {
        if given.is_empty() {
            beside(name).into_iter().collect()
        } else {
            given
        }
    };

    let history = args
        .history
        .clone()
        .unwrap_or_else(|| folder.join("doc.jsonl"));
    let files = Files {
        document: read(&args.file)?,
        media_type: args
            .media_type
            .clone()
            .unwrap_or_else(|| media_type_for(&args.file).to_string()),
        history: read(&history)?,
        history_witness: args
            .history_witness
            .clone()
            .or_else(|| beside("doc-witness.json"))
            .map(|p| read(&p))
            .transpose()?,
        did_histories: read_all(&or_beside(args.did_history.clone(), "did.jsonl"))?,
        did_witnesses: read_all(&or_beside(args.did_witness.clone(), "did-witness.json"))?,
        lists: or_beside(args.list.clone(), "list.jsonl")
            .iter()
            .map(|path| read_list(path))
            .collect::<Result<_, _>>()?,
        other_histories: read_all(&args.other_history)?,
    };
    let mut policies = Policies::default();
    if matches!(args.backdating_rule, Backdating::DistrustReplacedKeys) {
        policies.backdating = Box::new(DistrustReplacedKeys);
    }
    let want = want_from(args.want.as_deref(), args.date.as_deref())?;
    let now = now_from(args.now.as_deref())?;
    let report = files.check(want, args.log_id.as_deref(), now, &policies);

    if args.json {
        let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        println!("{json}");
    } else {
        print_report(&report);
    }
    Ok(())
}

fn run_address(args: AddressArgs) -> Result<(), String> {
    let media_type = args
        .media_type
        .as_deref()
        .unwrap_or_else(|| media_type_for(&args.file));
    let at_address = args.at_address.as_deref().map(Folder::load).transpose()?;
    let held = args.held.as_deref().map(Folder::load).transpose()?;
    let report = check_address(
        &read(&args.file)?,
        media_type,
        at_address.as_ref(),
        held.as_ref(),
        now_from(args.now.as_deref())?,
    );
    if args.json {
        let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        println!("{json}");
        return Ok(());
    }
    println!("EXPERIMENTAL. Do not rely on this for real decisions.\n");
    let show = |question: &str, finding: &Finding| {
        println!("{question}\n   {}: {}\n", finding.answer, finding.reason);
    };
    show(
        "Is it confirmed that the DID published this file?",
        &report.publisher,
    );
    show("Is it the newest version?", &report.newest);
    if let Some(did) = &report.named_did {
        println!("The document names: {did}");
    }
    if let Some(url) = &report.did_history_url {
        println!("Its DID history is at: {url}");
    }
    if let Some(url) = &report.document_history_url {
        println!("Its document history is at: {url}");
    }
    if let Some(count) = &report.approvals {
        println!(
            "Approvals: {} given, {} needed. The DID names the approvers.",
            count.given, count.needed
        );
    }
    print_warnings(&report.warnings);
    println!("\nThis tool does not fetch anything. It trusts that you fetched the files just now.");
    Ok(())
}

fn print_warnings(warnings: &[Warning]) {
    if !warnings.is_empty() {
        println!("\nWarnings:");
        for warning in warnings {
            println!("  - [{}] {}", warning.code, warning.message);
        }
    }
}

fn print_report(report: &Report) {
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
        let limit = if std::ptr::eq(finding, &q.publisher) && finding.answer == Answer::Yes {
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
    print_warnings(&report.warnings);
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
    let result = match Cli::parse().command {
        Command::Check(args) => run_check(args).map(|()| true),
        Command::Address(args) => run_address(args).map(|()| true),
        Command::Vhlog {
            history,
            witness,
            now,
        } => run_vhlog(&history, witness.as_deref(), now.as_deref()),
        Command::Test { dir } => cases::run(&dir),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("vh: {message}");
            ExitCode::from(2)
        }
    }
}
