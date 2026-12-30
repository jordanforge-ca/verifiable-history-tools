## Open Questions

*This section is non-normative.*

1. **Should the log hold the document's full text, or only its hash?** Today it holds only the hash, so a lost file cannot be recovered from it. If that stays, the proposal is that a publisher **MUST** keep every recorded file available.
2. **Where should this be defined?** The property, the service type and the `list-vh` format could go in doc-vh, in the DID methods, or in a specification of their own.
3. **What does taking a document off a list mean for its earlier versions?** In this draft, versions that a checkpoint covers stay published, with a warning, and all others become "can't tell". Should removal cancel every version instead, or only stop new ones?
4. **Is a middle level needed?** The DID could name one document's log identifier directly. That needs no list file, but the DID changes for each new document.
5. **Does the link need its own version number?** A property in the first record could say which version of these rules applies.
6. **Should `status` values be fixed, and should a version have an effective date?** That would let a reader find the version that applied on a given day, and tell a draft from a final version.
7. **How should a document move to another DID?** Today it starts a new log. Each log could name the other, so that a reader can follow it.
