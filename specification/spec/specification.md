## Specification

### Conformance

The key words **MAY**, **MUST**, **MUST NOT** and **SHOULD** are to be interpreted as described in BCP 14 [[spec:RFC2119]] [[spec:RFC8174]] when, and only when, they appear in all capitals, as shown here.

Each rule ends with the test cases that exercise it: `T` for `test-cases`, `A` for `address-cases`, `L` for `list-cases` and `V` for `did-vh-cases`. **Untested** marks what no case covers. Rules 1 to 26 describe what the checker does today. The names `publisher`, `DocumentList`, `records`, `includes` and `DocumentApprovers` are provisional.

### Common Rules

1. The publisher **MUST** be a `did:webvh` or `did:vh` DID, and **SHOULD** be a `did:webvh` DID if readers need to check at a web address. Its [[ref: DID history]] **MUST** verify as its DID method defines, including any witness approvals. *(T19, T20, T37, T38, V01, V07–V11)*
2. The [[ref: document history]] **MUST** be a doc-vh log. Entries before the first one that fails verification still count. That entry and all later ones do not. *(T10–T15, T26)*
3. Every version record **MUST** have a `publisher` property: the DID, optionally followed by `?versionId=` and the `versionId` of an entry in its DID history. *(T01, T24)*
4. The first entry fixes the publisher. Every later record **MUST** name the same DID. A version whose record names another DID is not published by either. *(T18, A35)*
5. The DID **MUST** exist first: its first entry's `versionTime` **MUST NOT** be later than that of the document history's first entry. *(T45, L14)*
6. The first record of a document history **SHOULD** cite a DID `versionId`. It contains a hash, so citing it shows the order without relying on a date. A cited version **MUST** be in the DID history and, in the base, **MUST** list the entry's signing keys. *(A33, A34, V01, V14. Untested with a list: a cited version that is not in the DID history.)*
7. A file is a recorded version only if the hash of its exact bytes is in a record's `files`. *(T01, T06, T07)*

### Base: Keys in the DID

These rules apply when the newest DID document the [[ref: verifier]] holds has no `DocumentList` service.

8. The key that signs the first entry **MUST** be listed under `assertionMethod` in the DID document in effect at that entry's `versionTime`. A DID entry with the same `versionTime` counts. *(T16, T22, T42–T44)*
9. Each key that signs a later entry **MUST** be listed in the same way at that entry's `versionTime`. *(T21, T35. Untested with several signers on one entry.)*
10. Nothing done later, by this DID or another, repairs a first entry that fails rule 8. *(T22, T42, T46, T47)*
11. Removing a key from the DID does not affect entries dated while it was listed. *(T02, T03, T08)*

### Signed List

These rules replace rules 8 to 11 when the newest DID document the verifier holds has a `DocumentList` service.

12. The DID document **MUST** have only one such service, and its `list` **MUST** be the log identifier of the [[ref: list]]. *(L01. Untested: two services, or one that can't be read.)*
13. The list **MUST** be a doc-vh log with that identifier, and its first record **MUST** name the DID, without a `versionId`, as `publisher`. *(L12. Untested: a list that names another DID, or a `versionId`.)*
14. A record in the list **MAY** have `records`, an array of objects. In each, `log` is a document's log identifier, and the optional `includes` is the `versionId` of an entry in that document's history. Records accumulate: a later entry adds to them and removes nothing. *(L01, L04, L05)*
15. A document counts only if the list names its log identifier. Otherwise the publisher is "can't tell". Its signing keys need not be in the DID. *(L01–L03, L08, L09)*
16. A copy of the document history **MUST** hold every entry the list `includes` for it. If it has a different entry at that number, that entry and all later ones are not from the publisher, and for earlier ones the publisher is "can't tell". If it ends before that entry, the publisher is "can't tell". *(L05–L07, L17. Untested: the earlier entries of a copy that differs.)*
17. If the list is missing, forked, or has entries that do not count, the publisher is "can't tell". The verifier **MUST NOT** fall back to rules 8 to 11. *(L10, L11, L13)*
18. The list **SHOULD** require a witness from its first entry. The DID **SHOULD** name its list before it lists any key under `assertionMethod`. *(L10. The second part is untested.)*

#### Example

*This section is non-normative.* These are parts of signed files in test case L01.

The service in the DID document:

```json
{
  "id": "#documents",
  "type": "DocumentList",
  "serviceEndpoint": "https://publisher.example/list.jsonl",
  "list": "doc-vh:QmP6C6JDaj5AGzhfxggHArgJ2cQiGg8UBgVMRjULWpwYT2"
}
```

The `state` of the list entry that names the document:

```json
{
  "version": "list",
  "status": "current",
  "title": "Documents",
  "publisher": "did:webvh:QmSG2v8LWo12r7LCeXBtMM2WCkBx27MLVLXgnbGfjtJjDX:publisher.example",
  "records": [
    { "log": "doc-vh:QmauZESkB8427D8z343e4frzUN14nfUZoL1josFWMUWEiU" }
  ]
}
```

The `state` of the document history entry that records version 1.0. A document in the base has the same form:

```json
{
  "version": "1.0",
  "status": "final",
  "title": "Widget Safety Notice",
  "publisher": "did:webvh:QmSG2v8LWo12r7LCeXBtMM2WCkBx27MLVLXgnbGfjtJjDX:publisher.example",
  "files": [
    {
      "hash": "QmevYzqBuT3DjDBLDndwmhDq8LdPF1ryA1QD7aCpRU4hAt",
      "mediaType": "text/markdown"
    }
  ]
}
```

### Verifying

19. A verifier **MUST** answer each of these separately, as "yes", "no" or "can't tell", with a reason: what the file is, which version it is, which DID published it, what changed and who signed each change, and whether saved files were enough. *(All T cases)*
20. From saved files alone, a verifier **MUST NOT** answer that a version is the newest. *(T01, T13)*
21. If two copies of one history both verify but differ, the verifier **MUST NOT** rely on either. *(T32, T40, L13, V07)*
22. In the base, if the DID history given ends before an entry and never lists its key, the publisher is "can't tell", not "no". The same applies, in both levels, to an entry dated at or after the time a did:vh DID's `heartbeat` promised a newer DID entry, if the copy given has none. *(T48–T50, V12, V13. The heartbeat is untested with a list.)*
23. A verifier **MUST** say that each `versionTime` is the signer's own claim. *(T01)*

### Confirming a File

This check is optional. It confirms a file by more than its signing keys: against the publisher's website, or by approvers or a list. A did:webvh DID gives that website. A did:vh DID gives none, so only approvers or a list can confirm its files, and it **SHOULD** name approvers.

24. The document's text **MUST** name its DID on a line starting `Published by: ` and **MUST** contain its log identifier. A line starting `History address: ` **MAY** give the location of the document history. With did:webvh, that location **MUST** be under the one the DID gives. With did:vh, the line is only a hint and confirms nothing. *(A13, A36, V16. Untested for files that are not text.)*
25. With did:webvh, the verifier gets both histories from the location the DID gives. It confirms the file only if the document history there records it and the rules above are met. Otherwise the publisher is "can't tell", or "no" where a rule above says so. With did:vh, or without the address, a file is confirmed only by rule 26, or by a list that `includes` its entry or a later one, wherever the histories came from. The verifier **MUST NOT** then answer that it is the newest. *(A01–A16, L20–L24, V16, V20)*
26. A DID **MAY** name approvers in one `DocumentApprovers` service, whose `witness` property has the form of the VH Log `witness` parameter. A file is then confirmed only if the threshold of the approvers in the newest DID document have approved its entry or a later one. Their proofs are in `doc-witness.json`, and are enough without the address. *(A19–A32, V17–V19. Untested together with a list.)*

### Proposed Additions

**These are proposals, and none is decided. The checker does not implement them, and no test covers them.**

**P1. A specific property name.** `publisherDid` replaces `publisher`, which another tool could validly fill with a company name.

**P2. A version for these rules.** The first record **MUST** have `linkVersion`, with the value `0.1` for this draft. If a verifier does not know the value, the publisher is "can't tell".

**P3. Defined statuses, and an effective date.**

- A document's `status` **MUST** be `draft`, `final`, `superseded` or `withdrawn`.
- A record **MAY** have `effective`, in the format of `versionTime`. Without it, a version takes effect at the `versionTime` of the entry that first made it `final`.
- The version that applied at a given time is found from the entries up to that time. Of the versions then `final` and in effect, it is the one that took effect last. If two took effect together, it is the one published later. If there are none, no version applied.
- "Latest" means the version that applies now, so a draft is never the latest. The `latest` value in the doc-vh register is unchanged.

**P4. Handing a document to another DID.** Rule 4 stays. The document continues in a new history under the new DID, and each history names the other:

- The first record of the new history has `continues`, with the old history's log identifier and its newest `versionId`: `{ "log": "doc-vh:Qm…", "includes": "4-Qm…" }`.
- The next entry of the old history has `continuedBy`, with the new log identifier, and deactivates the old history.
- A verifier **MUST NOT** treat the two as one document unless both statements are present and agree. Each version stays published by the DID its own history names.
