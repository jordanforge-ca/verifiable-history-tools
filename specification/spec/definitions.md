## Definitions

Terms defined in VH Log [[spec:vhlog]] and doc-vh [[spec:doc-vh]] that are not listed here have the meaning given there.

[[def: approver, approvers]]

~ A party that agrees to an entry of a log by signing it with its own separate key. The current VH Log and DID method drafts call an approver a *witness*, as defined in [Witnesses](https://identity.foundation/vhlog/next/#witnesses), and the property and file names here follow them. This specification names approvers by what they agree to: see [[ref: DID approver]] and [[ref: endorser]].

[[def: checkpoint, checkpoints]]

~ A record in the [[ref: list]] of a known good entry of a [[ref: document log]].

[[def: DID approver, DID approvers]]

~ An [[ref: approver]] of the [[ref: DID Log]]. It agrees to changes to the DID, such as a new key or naming a [[ref: list]].

[[def: DID Log, DID Logs]]

~ The did:webvh or did:vh log of the [[ref: publisher DID]], `did.jsonl`. It holds every version of the DID document.

[[def: document approvers]]

~ In the base, parties that a DID names to agree to each version of its documents. They are not approvers of a log.

[[def: document log, document logs]]

~ The doc-vh log of one document, `doc.jsonl`.

[[def: endorser, endorsers]]

~ An [[ref: approver]] of the [[ref: list]]. It agrees that a document goes on the list. It does not have to sign each new version of the document.

[[def: extension]]

~ A specification that builds on VH Log, as defined in [VH Log Extensions](https://identity.foundation/vhlog/next/#vh-log-extensions).

[[def: list, lists]]

~ A `list-vh` log that names a DID's documents, `list.jsonl`. See [The List](#the-list).

[[def: publisher DID]]

~ The DID that a document names as its publisher. In doc-vh, the *publisher* is the party that controls the [[ref: document log]]. This specification shows which DID that party acts for.

[[def: verifier, verifiers]]

~ Software that checks a file as defined here. It acts as the VH Log *Log Verifier* of each log.
