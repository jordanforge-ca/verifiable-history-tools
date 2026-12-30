# Test case format

One folder per case. Every file is plain text, so a program in any language can
run the cases. Files are stored byte for byte (see `.gitattributes`). Do not let
an editor change line endings.

**All keys here were made from fixed public labels. Never use them for real.**

## Files

| File | What it is |
|---|---|
| `expected.json` | What to check and the right answers. |
| `document.md` | The copy being checked. |
| `doc.jsonl` | The document history: a VH Log with the `doc-vh` extension. |
| `doc-witness.json` | Approvals for that history, if used. |
| `did.jsonl` | A `did:webvh` or `did:vh` history. |
| `did-witness.json` | Approvals for the DID history, if used. |

Other files are named by `expected.json`.

## expected.json

```json
{
  "title": "Short name",
  "description": "What the case shows",
  "kind": "check",
  "status": "must-pass",
  "inputs": {
    "document": "document.md",
    "history": "doc.jsonl",
    "didHistories": ["did.jsonl"],
    "now": "2026-12-01T00:00:00Z"
  },
  "expected": {
    "what": "yes",
    "version": "cant_tell",
    "publisher": "yes",
    "changes": "yes",
    "savedFiles": "yes"
  },
  "warnings": ["signing-time-unconfirmed"]
}
```

`kind` is `check` or `vhlog`.

`status` is `must-pass` or `open`.

### inputs

| Name | Meaning |
|---|---|
| `document` | The copy. A `.md` file is `text/markdown`. |
| `mediaType` | Optional. Overrides the type taken from the name. |
| `history` | The history file. |
| `historyWitness` | Optional. |
| `didHistories`, `didWitnesses` | Lists. Optional. |
| `otherHistories` | Other saved copies of the history. Optional. |
| `lists` | Copies of the DID's signed list, if it names one. Approvals are in `NAME-witness.json` beside each. Optional. |
| `want` | `latest` (the default) or a version such as `1.0`. |
| `date` | Ask which version applied on this date (`YYYY-MM-DD`, end of day UTC). Use instead of `want`. |
| `logId` | Optional. The `doc-vh:` identifier the reader expects. |
| `did` | Optional. The DID the reader expects. |
| `now` | The time to treat as the present, so results do not change over time. |

### expected

Each answer is `yes`, `no` or `cant_tell`. All five are given for `check`.

| Name | Question |
|---|---|
| `what` | Do the exact bytes match a recorded version? |
| `version` | Is it the version asked for? |
| `publisher` | Is it shown which DID published it? |
| `changes` | Is every change shown with the DID that signed it? |
| `savedFiles` | Could every check be done from the saved files? |

`copyVersion`, `publisherDid`, `recordedByList`, `confirmedBy` and `approvals` are
optional extra checks. `confirmedBy` and `approvals` are explained in
[`address-cases/README.md`](../address-cases/README.md).
`recordedByList` says whether the DID's list records this version, not only the
document.

For `vhlog` the history is checked as VH Log only, with no extension. The keys
are `valid` (every entry verifies), `entries` (how many verify) and
`lastVersionId`.

### warnings

Codes that must be among the warnings. Extra warnings are allowed.

| Code | Meaning |
|---|---|
| `signing-time-unconfirmed` | Dates are the signer's own claims. |
| `signing-key-since-removed` | The DID no longer lists the key. |
| `did-history-ends-before-entry` | The DID history given is too short. A key added or removed later would not be seen. |
| `history-has-invalid-entries` | The history is broken part way. |
| `did-history-has-invalid-entries` | Part of a DID history does not count. |
| `did-history-unusable` | A DID history could not be used at all. |
| `did-heartbeat-missed` | The DID promised regular entries, and the DID history given has stopped. |
| `history-forked` | Two copies verify but differ. |
| `line-endings` | Changing CRLF to LF would give a match. |
| `publisher-changed` | A later record names a different DID from the first. It does not count. |
| `approvers-not-used` | The DID names approvers for its documents and a list. Only the list's own approver counts. |
| `keys-listed-before-list` | The DID listed keys before it named its list. An old copy of it could hide the list. |
| `document-withdrawn` | The document was taken off the DID's list. |
| `list-ended` | The list was closed, or the copy given lacks an entry it promised. |
| `dated-before-cited-did-version` | The first entry is dated before the DID version it cites, so the date is wrong. |
| `version-not-recorded-by-list` | The DID's list names the document, but not this version. |
| `copy-names-another-history` | The copy states a different `doc-vh:` identifier. |

## Open cases

For an `open` case, `expected` holds the **right** answer, which the checker
does not give yet. A runner must:

1. show the case as open, never as passed;
2. fail it if a listed warning is missing;
3. fail it if the answers start to match, so a person looks at it.

See [`OPEN-QUESTIONS.md`](../OPEN-QUESTIONS.md).

## Adding a case

Make a folder with these files. The runner finds it. Cases written by
`crates/testgen` are rewritten when it runs, so edit them there. `cargo run -p
vh-testgen -- --check` says which saved files no longer match.

## Source of the example log

`00-vh-log-draft-example/log.jsonl` is the signed example log from the
[VH Log specification](https://github.com/decentralized-identity/vhlog) at
commit `d77b7f180788a08d65c539dd36c99d97cb8fd89f`. Each entry is put on one
line. Its repository places sample code in the specification under Apache 2.0.
