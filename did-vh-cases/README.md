# Cases for a DID with no web address

One folder per case. The publisher's DID is a `did:vh`. What the cases show is in
[OPEN-QUESTIONS.md](../OPEN-QUESTIONS.md#didvh-a-did-with-no-web-address).

**All keys here were made from fixed public labels. Never use them for real.**

Cases 01 to 15 use saved files only. Their format is in
[`test-cases/README.md`](../test-cases/README.md). Cases 16 to 20 ask whether the
publisher is confirmed. Their format is in
[`address-cases/README.md`](../address-cases/README.md), except that files from a
website are in `fetched/`, because a `did:vh` DID gives no address.

| Cases | What they cover |
|---|---|
| 01 to 06 | The keys in the DID, and a publisher that moves to another website |
| 07 to 11 | The rules for the DID's own history |
| 12, 13 | A DID that promises regular entries |
| 14, 15 | A signed list |
| 16 to 20 | Confirming a document with approvers or a list |

The cases are written by `crates/testgen/src/did_vh.rs`.
