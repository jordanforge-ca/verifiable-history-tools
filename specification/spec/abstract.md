## Abstract

A document, its verifiable history and a DID, linked together, let anyone pick up a file, even years later, and check which DID published it, which version it is and what changed.

This specification defines that link. It adds rules on top of doc-vh [[spec:doc-vh]], defines one new [[ref: extension]] of VH Log [[spec:vhlog]] and changes no other specification. The DID is a did:webvh [[spec:didwebvh]] or a did:vh [[spec:didvh]]. There are two levels:

| | Base | Signed list |
|---|---|---|
| **Suits** | One document, or a few | Many documents, and teams that share the work |
| **The DID** | Lists the keys that sign the document log | Names one list, once |
| **A document counts if** | Its signing keys are in the DID | The list names it |
| **Who must act** | The DID's controller and the document's signer. Document approvers are optional | Also an endorser, for every change to the list |
| **New document or key** | The DID changes when a new key is needed | A new document changes the list. The DID stays the same |

It covers public documents. Who is behind a DID, and whether a document's content is true, are out of scope.
