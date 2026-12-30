# Cases for the check at the publisher's address

One folder per case. The format is the one in
[`test-cases/README.md`](../test-cases/README.md), with these differences.

**All keys here were made from fixed public labels. Never use them for real.**

| File | What it is |
|---|---|
| `document.md` | The copy being checked. |
| `address/` | What the publisher's address returned: `did.jsonl`, one or more document histories, and the list with its proofs if there is one. |
| `carried/` | Files that came with the copy, with the same names. |

Files in `carried/` can't confirm anything, unless the DID's list records this
version. Their DID history also shows when the one at the address is out of date.

`kind` is `address`. The inputs are `document`, `atAddress` (left out when the
address was not reached), `held` (left out when nothing came with the copy) and
`now`.

Two answers are always given:

| Name | Question |
|---|---|
| `publisher` | Is it confirmed that the DID published this file? `cant_tell` means not confirmed. |
| `newest` | Is it the newest version at the address? |

These are optional extra checks:

| Name | Meaning |
|---|---|
| `copyVersion` | The version of this copy. |
| `confirmedBy` | What confirmed it: `address`, `list`, or both. |

Cases 01 to 18 test what the address and saved files confirm. Cases 19 to 23 test the links between the document, its history and the DID.

The cases are written by `crates/testgen/src/address.rs`.
