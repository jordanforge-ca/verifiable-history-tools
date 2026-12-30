## Definitions

Terms from VH Log [[spec:vhlog]] and doc-vh [[spec:doc-vh]], such as *entry*, *version record*, `versionId` and `versionTime`, have the meaning given there.

[[def: DID history]]

~ The did:webvh or did:vh log of the publisher's DID, `did.jsonl`.

[[def: document history]]

~ The doc-vh log of one document, `doc.jsonl`.

[[def: list]]

~ A VH Log of its own kind, `list-vh`, that names a DID's documents, `list.jsonl`. It is not a doc-vh log.

[[def: approver]]

~ A VH Log witness whose signature shows consent. For a list, every entry needs one. In the base, a DID can name approvers for its documents.

[[def: checkpoint]]

~ A record in the list, `includes`, that names a known good entry of a document's history.

[[def: verifier]]

~ Software that checks a file against these histories.
