# verifiable-history-tools

**A document, its verifiable history and a DID are simple on their own. Linked
together, they let anyone pick up a file, even years later, and check which DID
published it, which version it is and what changed.**

This joins two open specifications:

- **A DID** (`did:webvh`) says which keys may sign for a publisher, now and at
  any earlier time.
- **A verifiable history** (`doc-vh`) records every version of a document. Each
  entry is signed, and any later change to it shows.

The history files can be saved with a copy. It can then be checked without asking
the publisher or trusting the website it came from.

The goal is a small building block that works the same way for a policy, an agent
charter or a government program profile.

**This is an experiment. Do not rely on it for real decisions.**

## What works today

| You can check | Try it |
|---|---|
| This is a true copy, down to the last character | cases 01, 06 |
| Which version it is, and which one applied on a date | cases 02 to 05 |
| Which DID published it | cases 01, 16 |
| What changed, and which DID signed each change | cases 10 to 14 |
| All of that from saved files, after the website is gone | case 08 |
| Genuine old versions stay valid after keys are replaced | cases 02, 03 |
| A copy is the newest at the publisher's own address | address case 01 |
| Approvers named by the publisher have approved it (optional) | address cases 19, 20 |

It works with post-quantum signatures (ML-DSA) and with Ed25519. The checker is
written in Rust, never uses the network, and also builds for WebAssembly.

## See every test case

You need [rustup](https://rustup.rs). It installs the right Rust version itself.

```sh
cargo run -p vh -- test
```

It prints every case with the expected and the actual answer. A case that is
not solved says **OPEN**. It never counts as passing. Of the 51 cases, 48 pass
and 3 are open. For the cases at the publisher's address, add `address-cases`:
31 of 36 pass and 5 are open.

## The five questions

The checker answers each one on its own: **yes**, **no** or **can't tell**,
with a reason. There is no single "verified" result.

1. What is it? Is this a true copy of a recorded version?
2. Which version is it? Is it the latest, or the one that applied on a date?
3. Which DID published it?
4. What changed, and which DID signed each change?
5. Can all of this be checked from saved files, years later?

"Latest" is **can't tell** when you only have saved files. They cannot show
that nothing newer exists.

## Check a file

Put these files in one folder: the document, `doc.jsonl` (its history) and
`did.jsonl` (the DID history). Add `doc-witness.json` and `did-witness.json` if
approvals are used. Then:

```sh
cargo run -p vh -- check path/to/document.md
cargo run -p vh -- check path/to/document.md --date 2025-04-01
cargo run -p vh -- check path/to/document.md --want 1.0 --json
```

`--help` lists the other options. The tool never uses the network.

## Check at the publisher's address

`vh check` uses saved files only. `vh address` asks something else: does the
publisher's own address hold this file?

1. The document's text names its DID, its history and, optionally, the
   history's address.
2. The DID gives the website. A history address outside it is refused.
3. You fetch the DID history and the document history from there, into a folder.
4. If the address can't be reached, or doesn't hold this exact file, the answer
   is **can't tell**. It is not confirmed.

```sh
cargo run -p vh -- address path/to/document.md     # shows which DID and address
cargo run -p vh -- address path/to/document.md --at-address path/to/fetched
cargo run -p vh -- test address-cases
```

This confirms the file and shows whether it is the newest version there. See
[the details](OPEN-QUESTIONS.md#checking-at-the-publishers-address).

### Approvers, if the publisher wants them

A DID can name approvers for its documents, such as any 2 of 3. This is
optional. Each approver signs the document's newest history entry with their own
key. The approvals go in `doc-witness.json`, beside `doc.jsonl`.

- No single key, and not even the website, is then enough to publish a version.
- A copy saved with its approvals can be confirmed when the address can't be
  reached:

```sh
cargo run -p vh -- address path/to/document.md --held path/to/saved
```

`--held` is a folder with `did.jsonl`, `doc.jsonl` and `doc-witness.json`. If the
DID names no approvers, nothing changes. See [how a DID names
them](OPEN-QUESTIONS.md#approvers-named-in-the-did).

## The rules for the first entry

This is decided: the DID comes before the document. It must already list the key
that signs the history's first entry. No later entry can take over a history
started with an unlisted key. "First" goes by the signers' own claimed dates.

Two more rules are provisional. The first entry fixes the publisher, so a later
entry can't name another DID. It can also cite the exact version of the DID that
lists its key, which shows the order without trusting a date.

## Looking after keys

Like anything that relies on keys, this needs strong policy, security and
configuration. For example, keep signing keys off the web server.

These specifications already help:

- **Keys can be replaced without losing the past.** The DID records when each key
  was added and removed.
- **The next key can be committed in advance.** A thief with today's key can't
  then choose the next one. This is called pre-rotation.
- **Jobs are separate.** The key that changes the DID is not the key that signs
  documents.
- **Others can be required to approve.** Witnesses approve changes to the DID.

This repository tests two more: the [check at the publisher's
address](#check-at-the-publishers-address), and [optional
approvers](#approvers-if-the-publisher-wants-them) for documents.

## Known limits

In saved files alone, a false version signed with a stolen key can look genuine,
because dates are the signer's own claims. The address check stops that, unless
the website is broken into too. Approvers stop that as well, unless enough of
their keys are also stolen.

An old copy of the DID's history can hide that keys or approvers were replaced. A
website that is broken into can show an old version as the newest.

Eight test cases cover these limits. They are marked OPEN, because the checker
gives the wrong answer.
[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) has each case, and the other choices no
specification settles yet, such as how a document names its DID.

## What it does not tell you

- Who is behind a DID.
- Whether it is the DID you expected.
- Whether the document is true.
- That the publisher wrote it, or was first. Anyone can record any file in
  their own history under their own DID.

Also out of scope: credentials, communities and hosting documents. There is no
publishing tool yet.

## Specifications followed

| Specification | Exact version |
|---|---|
| [VH Log 0.1](https://github.com/decentralized-identity/vhlog) and its `doc-vh` example | commit `d77b7f180788a08d65c539dd36c99d97cb8fd89f` |
| [did:webvh 1.0](https://identity.foundation/didwebvh/v1.0/) | as published |
| did:webvh 1.1 with ML-DSA | [pull request #324](https://github.com/decentralized-identity/didwebvh/pull/324), commit `7b75cfea161c127f4bc69e007a77632d1fde3c9a` |

**Read this about did:webvh 1.1.** When this was written, the published 1.1
draft did not yet allow ML-DSA. That text was only in an open pull request. It
may change or be rejected. The library used here follows it.

The VH Log draft also says not to implement against it before it reaches Draft
status. This is an experiment, not a product.

ML-DSA-44 is the default for the DID and the document. Ed25519 also works, so
did:webvh 1.0 DIDs work.

## Layout

| Path | What it is |
|---|---|
| `crates/core` | The checker. No file or network access. Builds for WebAssembly. |
| `crates/cli` | The `vh` command. |
| `crates/testgen` | A small signer that writes the test files. |
| `test-cases` | One folder per case. Format: [test-cases/README.md](test-cases/README.md). |
| `address-cases` | The same, for the check at the publisher's address, with and without approvers. |
| `site` | The web page: the goal, the open questions and a few cases. |

DID history is checked by `didwebvh-rs`. Signatures are checked by
`affinidi-data-integrity`. Both are pinned to 0.11.1. The VH Log and `doc-vh`
rules are written in this repository.

## Test keys

**The test keys are made from fixed public labels. Anyone can recreate them.
Never use them for real.** The repository holds no other keys or secrets.

## Working on it

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p vh-core --target wasm32-unknown-unknown
cargo run -p vh-testgen   # rewrites test-cases/ and address-cases/ (not the VH Log example)
```

Rewriting the test files changes their signatures. The expected answers stay
the same.

## The web page

```sh
cargo build -p vh --locked
python3 site/build.py    # writes target/site
```

Open `target/site/index.html` in a browser. The words are in `site/index.html`.
The answers come from running the checker, and the build stops if they no longer
match the words. A merge to `main` publishes the page with GitHub Pages.
The look comes from the
[Verifiable History design system](https://github.com/jordanforge-ca/verifiable-history/tree/main/design/system).
Its fonts have their own licences, in `site/assets/fonts`.

## No endorsement

Neither the Decentralized Identity Foundation nor the authors of any libraries
used here endorse this repository.

## License

[Apache 2.0](LICENSE).
