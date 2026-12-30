//! Checks a copy of a document against its history (doc-vh on VH Log) and the
//! history of the DID that is said to have published it (did:webvh or did:vh).
//!
//! This library reads no files and opens no connections. Bytes go in, a
//! [`report::Report`] comes out.
//!
//! **Experimental.** It follows drafts that may change.

pub mod address;
pub mod check;
pub mod did_history;
pub mod didvh;
pub mod docvh;
pub mod keys;
pub mod list;
pub mod policy;
pub mod report;
pub mod time;
pub mod vhlog;

pub use address::{AddressInput, AddressReport, HistoryFiles, check_and_confirm, check_at_address};
pub use check::{CheckInput, Evidence, Want, check};
pub use policy::Policies;
pub use report::{Answer, ApprovalCount, ConfirmedBy, Report};
