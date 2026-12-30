//! The rules no specification gives. See `OPEN-QUESTIONS.md`.
//!
//! Two questions are still open, and their rules are **provisional** and
//! replaceable: [`PublisherNaming`] and [`BackdatingRule`]. One is decided, the
//! DID comes before the document: [`first_key_listed_before_history`].

use serde_json::Value;

use crate::check::Evidence;
use crate::did_history::Listing;
use crate::report::{Answer, Warning};
use crate::time::{self, Time};

/// Open question 1: how does a document name its DID?
pub trait PublisherNaming {
    fn publisher(&self, version_record: &Value) -> Option<Publisher>;
}

/// The DID a version record names, and the DID version it cites, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publisher {
    pub did: String,
    pub version_id: Option<String>,
}

/// Provisional: an extra `publisherDid` property in the version record. It holds
/// a DID, or a DID with `?versionId=` to cite one version of it.
pub struct PublisherProperty;

impl PublisherNaming for PublisherProperty {
    fn publisher(&self, version_record: &Value) -> Option<Publisher> {
        publisher_in(version_record)
    }
}

/// Reads the `publisherDid` property. A signed list has it too.
pub fn publisher_in(record: &Value) -> Option<Publisher> {
    let text = record.get("publisherDid")?.as_str()?;
    let (did, version_id) = match text.split_once("?versionId=") {
        Some((did, version_id)) => (did, Some(version_id.to_string())),
        None => (text, None),
    };
    Some(Publisher {
        did: did.to_string(),
        version_id,
    })
}

/// Question 2, **decided**: the DID comes before the document. It must exist
/// first and must already list, under `assertionMethod`, the key that signs the
/// history's first entry. No later entry can take over a history started with an unlisted key.
///
/// `first` is the lookup of that key in the DID document as it stood at the
/// first entry's date, and in the DID version the entry must cite. A DID entry
/// with that same time counts. The dates are the signers' own claims. The cited
/// version is not: its identifier holds a hash.
///
/// `None` means the rule does not limit the answer to "which DID published it?".
pub fn first_key_listed_before_history(first: &Listing) -> Option<(Answer, String)> {
    let prefix = "the first entry of the history was not signed by a key the DID already listed, and no later entry can change that";
    match first {
        Listing::Listed => None,
        Listing::NotListed(why) => Some((Answer::No, format!("{prefix}: {why}"))),
        Listing::CannotTell(why) => Some((
            Answer::CantTell,
            format!("the first entry of the history cannot be checked: {why}"),
        )),
    }
}

/// What a [`BackdatingRule`] gets to look at.
pub struct Signing<'a> {
    /// The date the entry claims for itself.
    pub claimed_time: Time,
    /// Whether the newest DID document we hold still lists the signing key.
    pub key_listed_now: bool,
    /// The time of the newest DID entry we hold.
    pub did_history_ends: Time,
    /// Anything else the reader brought. A later rule can use new kinds.
    pub evidence: &'a [Evidence<'a>],
}

pub struct Assessment {
    /// Replaces a "yes" to "which DID published it?" when set.
    pub downgrade: Option<(Answer, String)>,
    pub warnings: Vec<Warning>,
}

/// Open question 3: how do we stop a stolen old key from backdating?
pub trait BackdatingRule {
    fn assess(&self, signing: &Signing<'_>) -> Assessment;
}

fn warnings(signing: &Signing<'_>) -> Vec<Warning> {
    let claimed = time::format(signing.claimed_time);
    let mut out = vec![Warning::new(
        "signing-time-unconfirmed",
        format!(
            "Cannot confirm when this was signed. The date {claimed} is the signer's own claim. Someone holding a stolen old key could have written it later."
        ),
    )];
    if !signing.key_listed_now {
        out.push(Warning::new(
            "signing-key-since-removed",
            "The DID no longer lists the key that signed this. That is normal after a key change, but it is also what a stolen old key looks like.",
        ));
    }
    if signing.claimed_time > signing.did_history_ends {
        out.push(did_history_ends_warning(signing.did_history_ends));
    }
    out
}

/// The saved DID history stops before an entry that depends on it.
pub(crate) fn did_history_ends_warning(ends: Time) -> Warning {
    Warning::new(
        "did-history-ends-before-entry",
        format!(
            "The DID history given ends on {}, before an entry it is used to check. A key added or removed after that date would not be seen.",
            time::format(ends)
        ),
    )
}

/// Provisional default: answer from the signatures, and warn.
/// **This does not stop backdating.**
pub struct WarnOnly;

impl BackdatingRule for WarnOnly {
    fn assess(&self, signing: &Signing<'_>) -> Assessment {
        Assessment {
            downgrade: None,
            warnings: warnings(signing),
        }
    }
}

/// An alternative, kept to show the trade-off: do not trust a key the DID has
/// since removed. It also rejects genuine old versions after a key change.
pub struct DistrustReplacedKeys;

impl BackdatingRule for DistrustReplacedKeys {
    fn assess(&self, signing: &Signing<'_>) -> Assessment {
        Assessment {
            downgrade: (!signing.key_listed_now).then(|| {
                (
                    Answer::CantTell,
                    "the DID has since removed the signing key, and nothing shows the entry was signed before that".to_string(),
                )
            }),
            warnings: warnings(signing),
        }
    }
}

pub struct Policies {
    pub naming: Box<dyn PublisherNaming>,
    pub backdating: Box<dyn BackdatingRule>,
}

impl Default for Policies {
    fn default() -> Self {
        Policies {
            naming: Box::new(PublisherProperty),
            backdating: Box::new(WarnOnly),
        }
    }
}
