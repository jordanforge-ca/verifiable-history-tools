# Cases for a DID that names a signed list

One folder per case. The rule is in
[OPEN-QUESTIONS.md](../OPEN-QUESTIONS.md#a-signed-list-of-documents).

**All keys here were made from fixed public labels. Never use them for real.**

Cases 01 to 19 use saved files only. Their format is in
[`test-cases/README.md`](../test-cases/README.md). Cases 20 to 26 check at the
publisher's address. Their format is in
[`address-cases/README.md`](../address-cases/README.md).

| File | What it is |
|---|---|
| `did.jsonl` | The DID history. Its second entry names the list. |
| `list.jsonl` | The list: a `doc-vh` history whose entries name documents. |
| `list-witness.json` | The approvals the list needs. |
| `doc.jsonl` | The document history. None of its keys is in the DID. |

The cases are written by `crates/testgen/src/list.rs`.
