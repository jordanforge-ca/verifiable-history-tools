# verifiable-history-tools

**Experimental. Do not rely on it for real decisions.**

This tests one question with real software: can a DID be reliably linked to a
Markdown document that has its own history of versions?

Mostly yes, but **not against a stolen old key**. See [what is not solved](#what-is-not-solved).

## See every test case

You need [rustup](https://rustup.rs). It installs the right Rust version itself.

```sh
cargo run -p vh -- test
```

It prints every case with the expected and the actual answer. A case that is
not solved says **OPEN**. It never counts as passing.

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

A stolen signing key is then not enough to pass off a false copy. The thief
must control the website too. See [what it does and doesn't
stop](OPEN-QUESTIONS.md#checking-at-the-publishers-address).

### Approvers, if the publisher wants them

A DID can name approvers for its documents, such as any 2 of 3. This is
optional. Each approver signs the document's newest history entry with their own
key. The approvals go in `doc-witness.json`, beside `doc.jsonl`.

- Then the website and a signing key are not enough. The thief also needs
  enough approvers' keys.
- A copy saved with its approvals can be confirmed when the address can't be
  reached:

```sh
cargo run -p vh -- address path/to/document.md --held path/to/saved
```

`--held` is a folder with `did.jsonl`, `doc.jsonl` and `doc-witness.json`. If the
DID names no approvers, nothing changes. See [how a DID names
them](OPEN-QUESTIONS.md#approvers-named-in-the-did).

## What it does not tell you

- Who is behind a DID.
- Whether it is the DID you expected.
- Whether the document is true.
- That the publisher wrote it, or was first. Anyone can record any file in
  their own history under their own DID.

Also out of scope: credentials, communities and hosting documents. There is no
publishing tool yet.

## What is not solved

Someone who steals an old signing key can write entries and date them back to
when the key was still listed. The checker then says the DID published them. It
warns that it cannot confirm when they were signed. A warning is not a fix.

A related case needs no backdating. A saved DID history that stops before a key
was removed makes the removed key look current. The saved file alone cannot
show that it was cut short.

Checking [at the publisher's address](#check-at-the-publishers-address) stops
both, unless the website is taken over too. [Approvers named in the
DID](#approvers-if-the-publisher-wants-them) stop that as well, unless enough of
their keys are stolen, or an old DID history hides who the approvers are.

This question is still open. So is how a document should name its DID. Both
have provisional rules. See [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md).

## The rules for the first entry

This is decided: the DID comes before the document. It must already list the key
that signs the history's first entry. No later entry can take over a history
started with an unlisted key. "First" goes by the signers' own claimed dates.

Two more rules are provisional. The first entry fixes the publisher, so a later
entry can't name another DID. It can also cite the exact version of the DID that
lists its key, which shows the order without trusting a date.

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
