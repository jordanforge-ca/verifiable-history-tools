//! The three questions no specification answers yet. Each is one replaceable
//! rule. **All three choices are provisional.** See `OPEN-QUESTIONS.md`.

use serde_json::Value;

use crate::check::Evidence;
use crate::did_history::Listing;
use crate::report::{Answer, Warning};
use crate::time::{self, Time};

/// Open question 1: how does a document name its DID?
pub trait PublisherNaming {
    fn publisher(&self, version_record: &Value) -> Option<String>;
}

/// Provisional: an extra `publisher` property in the version record.
pub struct PublisherProperty;

impl PublisherNaming for PublisherProperty {
    fn publisher(&self, version_record: &Value) -> Option<String> {
        version_record
            .get("publisher")?
            .as_str()
            .map(str::to_string)
    }
}

/// Open question 2: who signs the first entry?
pub trait FirstEntryRule {
    /// What the first entry's signer means for the whole history. `None` means
    /// it does not limit the answer.
    fn limit(&self, first: &Listing) -> Option<(Answer, String)>;
}

/// Provisional: the DID must list the key that signed the first entry too.
pub struct RequireFirstKeyListed;

impl FirstEntryRule for RequireFirstKeyListed {
    fn limit(&self, first: &Listing) -> Option<(Answer, String)> {
        let prefix = "the first entry of the history was not signed by a key the DID listed";
        match first {
            Listing::Listed => None,
            Listing::NotListed(why) => Some((Answer::No, format!("{prefix}: {why}"))),
            Listing::CannotTell(why) => Some((Answer::CantTell, format!("{prefix}: {why}"))),
        }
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
        out.push(Warning::new(
            "did-history-ends-before-entry",
            format!(
                "The DID history given ends on {}, before this entry. A key change after that date would not be seen.",
                time::format(signing.did_history_ends)
            ),
        ));
    }
    out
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
    pub first_entry: Box<dyn FirstEntryRule>,
    pub backdating: Box<dyn BackdatingRule>,
}

impl Default for Policies {
    fn default() -> Self {
        Policies {
            naming: Box::new(PublisherProperty),
            first_entry: Box::new(RequireFirstKeyListed),
            backdating: Box::new(WarnOnly),
        }
    }
}
