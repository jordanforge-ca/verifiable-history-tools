# Cases for the check at the publisher's address

One folder per case. The format is the one in
[`test-cases/README.md`](../test-cases/README.md), with these differences.

**All keys here were made from fixed public labels. Never use them for real.**

| File | What it is |
|---|---|
| `document.md` | The copy being checked. |
| `address/` | What the publisher's address returned: `did.jsonl` and one or more document histories. |
| `carried/` | Files that came with the copy. Only the DID history is used, and only to show that the one at the address is out of date. |

`kind` is `address`. The inputs are `document`, `atAddress` (left out when the
address was not reached), `heldDidHistories` and `now`.

Two answers are always given:

| Name | Question |
|---|---|
| `publisher` | Does the publisher's address confirm that the DID published this file? `cant_tell` means not confirmed. |
| `newest` | Is it the newest version there? |

`copyVersion` is an optional extra check. The cases are written by
`crates/testgen/src/address.rs`.
