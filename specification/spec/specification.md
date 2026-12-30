## Specification

### Conformance

The key words **MAY**, **MUST**, **MUST NOT** and **SHOULD** are to be interpreted as described in BCP 14 [[spec:RFC2119]] [[spec:RFC8174]] when, and only when, they appear in all capitals, as shown here.

Each rule ends with the test cases that exercise it: `T` for `test-cases`, `A` for `address-cases`, `L` for `list-cases` and `V` for `did-vh-cases`. **Untested** marks what no case covers. Rules 1 to 31 describe what the checker does today. The names `publisherDid`, `list-vh`, `DocumentList`, `records`, `includes`, `withdrawn` and `DocumentApprovers` are provisional.

### Common Rules

1. The publisher **MUST** be a `did:webvh` or `did:vh` DID, and **SHOULD** be a `did:webvh` DID if readers need to check at a web address. Its [[ref: DID history]] **MUST** verify as its DID method defines, including any witness approvals. *(T19, T20, T37, T38, V01, V07–V11)*
2. The [[ref: document history]] **MUST** be a doc-vh log. Entries before the first one that fails verification still count. That entry and all later ones do not. *(T10–T15, T26)*
3. Every version record **MUST** have a `publisherDid` property: the DID, optionally followed by `?versionId=` and the `versionId` of an entry in its DID history. This leaves the plain name `publisher` free for other uses, such as a company name. *(T01, T24)*
4. The first entry fixes the publisher. Every later record **MUST** name the same DID. A version whose record names another DID is not published by either. *(T18, A35)*
5. The DID **MUST** exist first. The first record of a document history **MUST** cite a DID `versionId`. That contains a hash, so nobody can cite it before the DID version exists. Without it, the publisher is "can't tell". *(T45, T54)*
6. The cited version **MUST** be in the DID history and, in the base, **MUST** list the entry's signing keys. If the entry is dated before the version it cites, the date is wrong, and a verifier **MUST** warn. *(A33, A34, V01, V14, L14, L35)*
7. A file is a recorded version only if the hash of its exact bytes is in a record's `files`. *(T01, T06, T07)*

### Base: Keys in the DID

These rules apply when the newest DID document the [[ref: verifier]] holds has no `DocumentList` service.

8. The key that signs the first entry **MUST** be listed under `assertionMethod` in the DID document in effect at that entry's `versionTime`. A DID entry with the same `versionTime` counts. *(T16, T22, T42–T44)*
9. Each key that signs a later entry **MUST** be listed in the same way at that entry's `versionTime`. *(T21, T35. Untested with several signers on one entry.)*
10. Nothing done later, by this DID or another, repairs a first entry that fails rule 8. *(T22, T42, T46, T47)*
11. Removing a key from the DID does not affect entries dated while it was listed. *(T02, T03, T08)*

### Signed List

These rules replace rules 8 to 11 when the newest DID document the verifier holds has a `DocumentList` service.

12. The DID document **MUST** have only one such service. Its `serviceEndpoint` is an object: `log` is the identifier of the [[ref: list]], starting `list-vh:`, and `src` is where to get it, at `<src>/list.jsonl`, with its approvals at `<src>/list-witness.json`. *(L01. Untested: two services, or one that can't be read.)*
13. The list **MUST** be a VH Log with that identifier. The `state` of each entry **MUST** have `publisherDid`, which names the DID, and `records`, an array that may be empty. The first entry **MUST** cite a DID `versionId`. *(L01, L12. Untested: a list that names another DID, or cites no version.)*
14. Each record has `log`, a document's log identifier, and **MAY** have `includes` or `withdrawn`. Records accumulate: a later entry adds to them and removes nothing. *(L01, L04, L05)*
15. A document counts only if the list names it. Otherwise the publisher is "can't tell". Its signing keys need not be in the DID. *(L01–L03, L08, L09)*
16. `includes` is a [[ref: checkpoint]]: the `versionId` of a good entry in the document's history. That entry and all before it count, in any copy that holds it. If a copy has a different entry at that number, that entry and all later ones are not from the publisher. Anything else in a copy that lacks a checkpoint is "can't tell". A publisher **SHOULD** add checkpoints regularly. *(L05–L07, L17, L27. Untested: the earlier entries of a copy that differs.)*
17. If the list is missing, forked, or has entries that do not count, the publisher is "can't tell". The verifier **MUST NOT** fall back to rules 8 to 11. *(L10, L11, L13)*
18. Every entry of the list **MUST** need a witness, its [[ref: approver]]. An approver's key **MUST NOT** also sign the list. A list that breaks this rule confirms nothing. *(L10, L34, L36, L37)*
19. A publisher that starts with a list **MUST** name it in the DID before the DID lists any key under `assertionMethod`. A publisher that moves up from the base cannot, so an old copy of its DID history can hide the list. A verifier **MUST** warn of that. *(L19, L35, L39)*
20. `"withdrawn": true` takes a document off the list for good. Entries that a checkpoint covers still count, with a warning. For all others the publisher is "can't tell". *(L28, L29)*
21. A list ends when it is deactivated, or when the copy given lacks an entry that its `heartbeat` promised. An entry dated from then on is "can't tell", unless a checkpoint covers it. Earlier entries still count, and the verifier **MUST** warn. *(L30–L33)*

#### Example

*This section is non-normative.* These are parts of signed files in test case L01.

The service in the DID document:

```json
{
  "id": "#documents",
  "serviceEndpoint": {
    "log": "list-vh:QmbSVFP8yfGnmYxgaeYpPsftkiPPGStjjaxFDaDLxv9cef",
    "src": "https://publisher.example/list"
  },
  "type": "DocumentList"
}
```

The `state` of the list entry that names the document:

```json
{
  "publisherDid": "did:webvh:QmVLMYnDp6VP94cyqWSJZMZuWXK7wYdjubALckzYa6HJbP:publisher.example",
  "records": [
    {
      "log": "doc-vh:QmcqNePWG2rA3Xax5HPjguupv6Mrk7wcTnrWXKqxsNJSgN"
    }
  ]
}
```

A record that adds a checkpoint has `includes` beside `log`, such as `"includes": "3-Qm…"`.

The `state` of the document history entry that records version 1.0. A document in the base has the same form:

```json
{
  "version": "1.0",
  "status": "final",
  "title": "Widget Safety Notice",
  "publisherDid": "did:webvh:QmVLMYnDp6VP94cyqWSJZMZuWXK7wYdjubALckzYa6HJbP:publisher.example",
  "files": [
    {
      "hash": "QmVPGDnhqEoPBxH6RbFHv7PeTr7j5X61qnPBQV2k8QYqGC",
      "mediaType": "text/markdown"
    }
  ]
}
```

The first entry of that history cites the DID version that names the list:

```json
{
  "publisherDid": "did:webvh:QmVLMYnDp6VP94cyqWSJZMZuWXK7wYdjubALckzYa6HJbP:publisher.example?versionId=2-QmadgXXJKbsBD8vjYtUWLpqU1FfkpAnvxX1vVuK16KoKJF"
}
```

### Verifying

22. A verifier **MUST** answer each of these separately, as "yes", "no" or "can't tell", with a reason: what the file is, which version it is, which DID published it, what changed and who signed each change, and whether saved files were enough. *(All T cases)*
23. From saved files alone, a verifier **MUST NOT** answer that a version is the newest. *(T01, T13)*
24. If two copies of one history both verify but differ, the verifier **MUST NOT** rely on either. *(T32, T40, L13, V07)*
25. In the base, if the DID history given ends before an entry and never lists its key, the publisher is "can't tell", not "no". The same applies, in both levels, to an entry dated at or after the time a did:vh DID's `heartbeat` promised a newer DID entry, if the copy given has none. *(T48–T50, V12, V13. The DID's heartbeat is untested with a list.)*
26. A verifier **MUST** say that each `versionTime` is the signer's own claim, and which DID and list entries its answer relied on. *(T01)*
27. A reader **MAY** give the DID they expect. Any other publisher is then a "no". *(T51–T53)*
28. In the base, a DID **MAY** name approvers in one `DocumentApprovers` service, whose `witness` property has the form of the VH Log `witness` parameter. The publisher is then "yes" only if the threshold of the approvers in the newest DID document have approved the file's entry or a later one. Their proofs are in `doc-witness.json`. If the DID also names a list, these approvers are not used, and the verifier **MUST** warn. *(T55, T56, A19–A32, L38, V17–V19)*

### Confirming a File

This check is optional. It asks for more than the signing keys: the publisher is "yes" only if the publisher's website, the approvers of rule 28 or a checkpoint confirms the file. A did:webvh DID gives that website. A did:vh DID gives none, so a did:vh DID without a list **SHOULD** name approvers.

29. The document's text **MUST** name its DID on a line starting `Published by: ` and **MUST** contain its log identifier. For a file that is not text, the reader gives the DID. A line starting `History address: ` **MAY** give the location of the document history. With did:webvh, that location **MUST** be under the one the DID gives. With did:vh, the line is only a hint and confirms nothing. *(A13, A36, V16. Untested at a website for files that are not text.)*
30. With did:webvh, the verifier gets both histories from the location the DID gives. The website confirms the file only if the document history there records it and the rules above are met. *(A01–A16, L20, L23, L24)*
31. Approvals and checkpoints are enough without the website, wherever the files came from. The verifier **MUST NOT** then answer that the version is the newest. *(A20, L21, L22, V16, V20)*

### Proposed Additions

**These are proposals, and none is decided. The checker does not implement them, and no test covers them.** P1, a specific property name, was adopted and is now rule 3.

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
