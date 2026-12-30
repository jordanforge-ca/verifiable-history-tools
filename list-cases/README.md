# Cases for a DID that names a signed list

One folder per case. The rule is in
[OPEN-QUESTIONS.md](../OPEN-QUESTIONS.md#a-signed-list-of-documents).

**All keys here were made from fixed public labels. Never use them for real.**

Cases 01 to 19 and 27 to 38 use saved files only. Their format is in
[`test-cases/README.md`](../test-cases/README.md). Cases 20 to 26 check at the
publisher's address. Their format is in
[`address-cases/README.md`](../address-cases/README.md).

| File | What it is |
|---|---|
| `did.jsonl` | The DID history. Its second entry names the list, and its third lists a key for something else. In cases 19 and 38 the key was there first. |
| `list.jsonl` | The list: a `list-vh` history whose entries name documents. |
| `list-witness.json` | The endorsers' signatures. |
| `doc.jsonl` | The document history. None of its keys is in the DID. |

| Cases | What they cover |
|---|---|
| 01 to 07 | Documents on the list, new keys, and a checkpoint |
| 08 to 14 | Documents and lists that do not count |
| 15 to 19 | Stolen document keys, and old copies |
| 20 to 26 | The check at the publisher's address |
| 27 to 33 | A second checkpoint, documents taken off the list, and lists that end |
| 34 to 38 | The endorser, and the order in which the DID names its list |

The cases are written by `crates/testgen/src/list.rs`.
