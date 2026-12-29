## Open Questions

*This section is non-normative.*

1. **Should the history hold the document's full text, or only its hash?** Today it holds only the hash, so a lost file cannot be recovered from it. If that stays, the proposal is that a publisher **MUST** keep every recorded file available.
2. **Where should this be defined?** The property, the two service types and the list format could go in doc-vh, in the DID methods, or in a specification of their own.
3. **How is a document taken off a list?** Records only accumulate. A publisher can mark its versions `withdrawn` or deactivate its history, but the list still names it.
4. **Is a middle level needed?** The DID could name one document's log identifier directly. That needs no list file, but the DID changes for each new document.
