## Specification

### Conformance

As well as sections marked as non-normative, all examples and notes in this specification are non-normative. Everything else in this specification is normative.

The key words **MAY**, **MUST**, **MUST NOT**, **OPTIONAL**, **REQUIRED** and **SHOULD** are to be interpreted as described in BCP 14 [[spec:RFC2119]] [[spec:RFC8174]] when, and only when, they appear in all capitals, as shown here.

The names `publisherDid`, `list-vh`, `DocumentList`, `records`, `includes`, `withdrawn` and `DocumentApprovers` are provisional.

### Overview

*This section is non-normative.*

Two or three logs are linked, and all of them can be saved with a copy of the document:

1. The [[ref: DID Log]] shows which keys the DID listed, and when. It can also name a [[ref: list]].
2. The [[ref: document log]] names the DID, and records the hash of each version of the document.
3. The list, if there is one, names the document log.

A [[ref: verifier]] answers "yes", "no" or "can't tell". Below, "the publisher is can't tell" means that it cannot show which DID published the file.

### Linking a Document to a DID

#### The Document Log

1. A document log **MUST** be a doc-vh log [[spec:doc-vh]]. As in VH Log, entries before the first one that fails verification still count.
2. A file is a recorded version only if the hash of its exact bytes is in the `files` of a version record.
3. Every version record **MUST** have a `publisherDid` property. Its value is the [[ref: publisher DID]], or that DID with the `versionId` DID URL parameter.
4. Every version record **MUST** name the same DID as the first. A version whose record names another DID is not published by either.
5. The first version record **MUST** include a `versionId`, which *cites* a version of the DID. Without one, the publisher is "can't tell".

::: example
The `state` of the first entry of a document log, shortened. It cites the second version of the DID:

```json
{
  "publisherDid": "did:webvh:QmVLMYnDp6VP94cyqWSJZMZuWXK7wYdjubALckzYa6HJbP:publisher.example?versionId=2-QmadgXXJKbsBD8vjYtUWLpqU1FfkpAnvxX1vVuK16KoKJF"
}
```
:::

::: example
The `state` of a later entry, which records version 1.0:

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
:::

::: note
A `versionId` contains a hash, so nobody can cite it before that DID version exists. This shows that the DID came first, without relying on a date. The name `publisherDid` leaves `publisher` free for other uses, such as a company name.
:::

#### The Publisher DID

1. The publisher DID **MUST** be a `did:webvh` or `did:vh` DID. It **SHOULD** be a `did:webvh` DID if readers need to check at a web address.
2. Its DID Log **MUST** verify as its DID method defines, including any proofs from [[ref: DID approvers]]. If an entry fails verification, what the DID says from then on is unknown, and the publisher is "can't tell" for anything that depends on it.
3. The cited version **MUST** be in the DID Log.
4. An entry of the document log dated after the DID was deactivated is not from the publisher.
5. If a first entry is dated before the DID version it cites, its date is wrong, and the verifier **MUST** warn.

### Base: Keys in the DID

This section applies when the newest DID document the verifier holds has no `DocumentList` service.

1. Each key that signs an entry of the document log **MUST** be listed under `assertionMethod` in the DID document in effect at that entry's `versionTime`. A DID version with the same `versionTime` is in effect.
2. The DID version that the first entry cites **MUST** also list the keys that sign that entry.
3. If the first entry fails these rules, no later change to this DID or another repairs it.

Removing a key from the DID does not affect entries dated while it was listed.

#### Document Approvers

A DID in the base **MAY** name [[ref: document approvers]], in one service of type `DocumentApprovers`. Its `witness` property has the form of the VH Log [`witness` parameter](https://identity.foundation/vhlog/next/#the-witness-parameter).

The publisher is then "yes" only if the threshold of the document approvers in the newest DID document have approved the file's entry or a later one. Their proofs are in `doc-witness.json`, in the form of a [witness proofs file](https://identity.foundation/vhlog/next/#the-witness-proofs-file).

If the DID also names a list, document approvers are not used, and the verifier **MUST** warn.

### Signed List

This section replaces [Base: Keys in the DID](#base-keys-in-the-did) when the newest DID document the verifier holds has a `DocumentList` service.

#### The List

A list is a log of its own [[ref: extension]], `list-vh`. It **MUST** be created, updated and verified as defined in VH Log [[spec:vhlog]], together with the rules here. VH Log requires an extension to [define six things](https://identity.foundation/vhlog/next/#what-an-extension-defines):

| VH Log requires | list-vh defines |
|---|---|
| The `state` object | A [list record](#list-records). |
| The log identifier | `list-vh:<SCID>`. |
| Obtaining the log | From the location in the [list service](#the-list-service), or with the document. |
| The specification version parameter | `specVersion`, as defined by VH Log. |
| The read interface | The checks in this specification. |
| The result for a deactivated log | The documents on the list, for entries dated before it ended. See [When a List Ends](#when-a-list-ends). |

The log file is `list.jsonl`, and the witness proofs file is `list-witness.json`.

1. The `witness` parameter **MUST** be active for every entry. The list's witnesses are its [[ref: endorsers]].
2. The key of an endorser **MUST NOT** also sign the list.

If a list breaks either rule, the publisher is "can't tell" for every document on it.

#### List Records

The `state` of each entry that has one **MUST** be a *list record*, a JSON object with:

- `publisherDid` is **REQUIRED**. It names the DID that names the list. In the first entry it **MUST** cite a version of the DID.
- `records` is **REQUIRED**. An array, which **MAY** be empty, of JSON objects with:
  - `log` is **REQUIRED**. The log identifier of a document.
  - `includes` is **OPTIONAL**. A [[ref: checkpoint]]: the `versionId` of a good entry of that document's log.
  - `withdrawn` is **OPTIONAL**. If `true`, the document is taken off the list for good.

Records add up from entry to entry, as a VH Log [combined result](https://identity.foundation/vhlog/next/#combined-results). A later entry adds to them and removes nothing.

::: example
The `state` of the list entry that names the document above:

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
:::

#### The List Service

The DID document **MUST NOT** have more than one service of type `DocumentList`. Its `serviceEndpoint` **MUST** be a map with:

- `log` is **REQUIRED**. The log identifier of the list.
- `src` is **OPTIONAL**. An `https` URL naming the location of the list. The log file is at `<src>/list.jsonl` and the witness proofs file at `<src>/list-witness.json`.

::: example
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
:::

A publisher that starts with a list **MUST** name it in the DID before the DID lists any key under `assertionMethod`. A publisher that moves up from the base cannot, so an old copy of its DID Log can hide the list. A verifier **MUST** warn of that.

#### Documents on the List

1. A document counts only if the list names it. Otherwise the publisher is "can't tell". Its signing keys need not be in the DID.
2. If a copy of the document log holds a checkpoint, that entry and all before it count.
3. If a copy has a different entry in the place of a checkpoint, that entry and all later ones are not from the publisher.
4. Any other entry in a copy that lacks a checkpoint is "can't tell".
5. After a document is withdrawn, only the entries that a checkpoint covers count, and the verifier **MUST** warn. All others are "can't tell".
6. If the list is missing, or any entry of it fails verification, the publisher is "can't tell". The verifier **MUST NOT** use the base rules instead.

A publisher **SHOULD** add checkpoints regularly.

#### When a List Ends

A list ends when it is deactivated, including by a [missed heartbeat](https://identity.foundation/vhlog/next/#heartbeat). An entry of a document log dated from then on is "can't tell", unless a checkpoint covers it. Earlier entries still count, and the verifier **MUST** warn.

### Checking a File

1. A verifier **MUST** answer each of these separately, as "yes", "no" or "can't tell", with a reason:
   - what the file is;
   - which version it is;
   - which DID published it;
   - what changed, and who signed each change;
   - whether saved files were enough.
2. A verifier **MUST** say that each `versionTime` is the signer's own claim, and which entries of the DID Log and the list its answer relied on.
3. From saved files alone, a verifier **MUST NOT** answer that a version is the newest.
4. If two copies of one log both verify but differ, the log is [forked](https://identity.foundation/vhlog/next/#comparing-copies-of-a-log), and the verifier **MUST NOT** rely on either.
5. In the base, if the DID Log given ends before an entry and never lists its key, the publisher is "can't tell", not "no". The copy may only be out of date.
6. If a did:vh DID Log has missed its heartbeat, the publisher is "can't tell" for entries dated at or after the deadline.
7. A reader **MAY** give the DID they expect. Any other publisher is then a "no".

#### Confirming a File

This check is **OPTIONAL**. It asks for more than signing keys. The publisher is "yes" only if one of these also confirms the file:

- **The publisher's website.** The document log there records the file, and the rules above are met. Only a did:webvh DID gives a website.
- **[[ref: Document approvers]],** in the base.
- **A [[ref: checkpoint]],** with a list.

Document approvers and checkpoints are enough without the website, wherever the logs came from. The verifier **MUST NOT** then answer that the version is the newest. A did:vh DID without a list **SHOULD** name document approvers, because nothing else can confirm its files.

1. The document's text **MUST** contain its log identifier, and **MUST** name the DID on a line starting `Published by: `. For a file that is not text, the reader gives the DID.
2. A line starting `History address: ` **MAY** give the location of the document log. With did:webvh, it **MUST** be under the location that the DID gives. With did:vh, it is only a hint.
3. To check at the website, the verifier gets the DID Log from the location that the DID gives, and the document log from the history address or elsewhere under that location.

### Test Coverage

*This section is non-normative.* The checker does what this specification says, except for the [proposed additions](#proposed-additions). `T` is a case in `test-cases`, `A` in `address-cases`, `L` in `list-cases` and `V` in `did-vh-cases`.

| Section | Cases | Untested |
|---|---|---|
| [The Document Log](#the-document-log) | T01, T06, T07, T10–T15, T18, T24, T26, T54, A35 | |
| [The Publisher DID](#the-publisher-did) | T19, T20, T37, T38, T45, V01, V07–V11, V14, A34, L14, L35 | A deactivated did:webvh DID, or a deactivated DID with a list |
| [Base: Keys in the DID](#base-keys-in-the-did) | T02, T03, T08, T16, T21, T22, T35, T42–T47, A33 | Several signers on one entry |
| [Document Approvers](#document-approvers) | T55, T56, A19–A32, L38, V17–V19 | |
| [The List](#the-list) | L01, L10, L12, L34, L36, L37 | |
| [List Records](#list-records) | L01, L04, L05 | A list that names another DID, or cites no version |
| [The List Service](#the-list-service) | L01, L19, L35, L39 | Two services, or one that can't be read |
| [Documents on the List](#documents-on-the-list) | L01–L11, L17, L27–L29 | The earlier entries of a copy that differs from a checkpoint |
| [When a List Ends](#when-a-list-ends) | L30–L33 | |
| [Checking a File](#checking-a-file) | T01, T13, T32, T40, T48–T53, L13, V07, V12, V13 | The DID's heartbeat together with a list |
| [Confirming a File](#confirming-a-file) | A01–A18, A36, L20–L26, V16–V20 | A file that is not text, at a website |

### Proposed Additions

*This section is non-normative.* These are proposals, and none is decided. The checker does not implement them. P1, a specific property name, was adopted as `publisherDid`.

::: issue P2: A version for these rules
The first record **MUST** have `linkVersion`, with the value `0.1` for this draft. If a verifier does not know the value, the publisher is "can't tell".
:::

::: issue P3: Defined statuses, and an effective date
- A document's `status` **MUST** be `draft`, `final`, `superseded` or `withdrawn`.
- A record **MAY** have `effective`, in the format of `versionTime`. Without it, a version takes effect at the `versionTime` of the entry that first made it `final`.
- The version that applied at a given time is found from the entries up to that time. Of the versions then `final` and in effect, it is the one that took effect last. If two took effect together, it is the one published later. If there are none, no version applied.
- "Latest" means the version that applies now, so a draft is never the latest. The `latest` value in the doc-vh register is unchanged.
:::

::: issue P4: Handing a document to another DID
The rule that the publisher DID never changes stays. The document continues in a new log under the new DID, and each history names the other:

- The first record of the new log has `continues`, with the old log's log identifier and its newest `versionId`: `{ "log": "doc-vh:Qm…", "includes": "4-Qm…" }`.
- The next entry of the old log has `continuedBy`, with the new log identifier, and deactivates the old log.
- A verifier **MUST NOT** treat the two as one document unless both statements are present and agree. Each version stays published by the DID its own log names.
:::
