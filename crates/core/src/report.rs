//! The result. There is deliberately no single "verified" value.

use std::fmt;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Yes,
    No,
    CantTell,
}

impl fmt::Display for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Answer::Yes => "yes",
            Answer::No => "no",
            Answer::CantTell => "can't tell",
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub answer: Answer,
    pub reason: String,
}

impl Finding {
    pub fn new(answer: Answer, reason: impl Into<String>) -> Self {
        Finding {
            answer,
            reason: reason.into(),
        }
    }
    pub fn yes(reason: impl Into<String>) -> Self {
        Self::new(Answer::Yes, reason)
    }
    pub fn no(reason: impl Into<String>) -> Self {
        Self::new(Answer::No, reason)
    }
    pub fn cant_tell(reason: impl Into<String>) -> Self {
        Self::new(Answer::CantTell, reason)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Questions {
    /// 1. Is this a true copy of a recorded version?
    pub what: Finding,
    /// 2. Is it the version the reader asked for?
    pub version: Finding,
    /// 3. Is it shown which DID published it?
    pub publisher: Finding,
    /// 4. Is every change shown, with the DID that signed it?
    pub changes: Finding,
    /// 5. Could all of this be checked from the saved files?
    pub saved_files: Finding,
}

#[derive(Debug, Clone, Serialize)]
pub struct Warning {
    pub code: &'static str,
    pub message: String,
}

impl Warning {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Warning {
            code,
            message: message.into(),
        }
    }
}

/// The recorded version the copy matches.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyInfo {
    pub version: String,
    /// The status the history gives that version now.
    pub status: String,
    /// The log entry that first recorded these bytes.
    pub log_entry: u64,
    pub recorded_at: String,
}

/// One log entry: what changed and who signed it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub log_entry: u64,
    pub time: String,
    pub what: String,
    /// The DID the version record names.
    pub did: Option<String>,
    /// Whether that DID stands behind the entry. Without a list: it listed every
    /// signing key on that date. With one: its list names this document.
    pub did_listed_key: Answer,
    pub signing_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub experimental: bool,
    pub questions: Questions,
    pub copy: Option<CopyInfo>,
    /// Set only when question 3 is "yes".
    pub publisher_did: Option<String>,
    /// The `doc-vh:` name of the list the DID names, if it names one.
    pub document_list: Option<String>,
    /// Whether that list records this version, not only the document.
    pub recorded_by_list: bool,
    pub log_id: Option<String>,
    pub changes: Vec<Change>,
    pub warnings: Vec<Warning>,
}
