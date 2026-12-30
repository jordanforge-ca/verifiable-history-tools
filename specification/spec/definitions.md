## Definitions

Terms defined in VH Log [[spec:vhlog]] and doc-vh [[spec:doc-vh]] that are not listed here have the meaning given there.

[[def: approver, approvers]]

~ A party whose signature shows consent. The approvers of a [[ref: list]] are its VH Log [[ref: witnesses]]. [[ref: Document approvers]] are named in the DID instead.

[[def: checkpoint, checkpoints]]

~ A record in the [[ref: list]] of a known good entry of a [[ref: document log]].

[[def: DID Log, DID Logs]]

~ The did:webvh or did:vh log of the [[ref: publisher DID]], `did.jsonl`. It holds every version of the DID document.

[[def: document approvers]]

~ In the base, the keys that a DID names to approve its documents.

[[def: document log, document logs]]

~ The doc-vh log of one document, `doc.jsonl`.

[[def: extension]]

~ A specification that builds on VH Log, as defined in [VH Log Extensions](https://identity.foundation/vhlog/next/#vh-log-extensions).

[[def: list, lists]]

~ A `list-vh` log that names a DID's documents, `list.jsonl`. See [The List](#the-list).

[[def: publisher DID]]

~ The DID that a document names as its publisher. In doc-vh, the *publisher* is the party that controls the [[ref: document log]]. This specification shows which DID that party acts for.

[[def: verifier, verifiers]]

~ Software that checks a file as defined here. It acts as the VH Log *Log Verifier* of each log.

[[def: witness, witnesses]]

~ A party that approves the entries of a log, as defined in [Witnesses](https://identity.foundation/vhlog/next/#witnesses).
