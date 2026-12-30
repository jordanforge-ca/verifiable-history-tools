## Open Questions

*This section is non-normative.*

1. **Should the history hold the document's full text, or only its hash?** Today it holds only the hash, so a lost file cannot be recovered from it. If that stays, the proposal is that a publisher **MUST** keep every recorded file available.
2. **Where should this be defined?** The property, the two service types and the `list-vh` format could go in doc-vh, in the DID methods, or in a specification of their own.
3. **What does withdrawing a document mean for its earlier versions?** In this draft, versions that a checkpoint covers stay published, with a warning, and all others become "can't tell". Should withdrawal cancel every version instead, or only stop new ones?
4. **Is a middle level needed?** The DID could name one document's log identifier directly. That needs no list file, but the DID changes for each new document.
