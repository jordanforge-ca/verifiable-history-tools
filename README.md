# verifiable-history-tools

**A document, its verifiable history and a DID are simple on their own. Linked
together, they let anyone pick up a file, even years later, and check which DID
published it, which version it is and what changed.**

This joins two open specifications:

- **A DID** (`did:webvh` or `did:vh`) says which keys may sign for a publisher,
  now and at any earlier time.
- **A verifiable history** (`doc-vh`) records every version of a document. Each
  entry is signed, and any later change to it shows.

The history files can be saved with a copy. It can then be checked without asking
the publisher or trusting the website it came from.

The goal is a small building block that works the same way for a policy, an agent
charter or a government program profile.

**This is an experiment. Do not rely on it for real decisions.**

The rules are written down in a [draft
specification](https://jordanforge-ca.github.io/verifiable-history-tools/specification/).
Its proposals and open questions are not decided.

## Two levels

Start with the base. Add the list when you need it.

| | The base | With a signed list |
|---|---|---|
| **Suits** | One document, or a few | Many documents, and teams that share the work |
| **How the DID points to a document** | It lists the keys that sign it | It names one list, once. The list names each document |
| **A new document** | May need a new key in the DID | One new list entry. The DID doesn't change |
| **A new version with a new key** | The DID must list the key | Neither the DID nor the list changes |
| **Which documents count** | Any signed with a key the DID lists | Only those on the list |
| **Who must act** | The DID's controller and the document's signer | Also an endorser, for every change to the list |
| **Files to keep with a copy** | Two histories | Two histories, the list and its approvals |

The checker follows what the DID says. If the DID names a list, the list decides.
If it names none, its keys decide.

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
| Document approvers named by the publisher have approved it (optional, without a list) | address cases 19, 20 |
| It is on the publisher's signed list (optional) | list cases 01, 04 |
| New versions and keys, with no change to the DID or the list | list cases 02, 03 |
| A stolen key is shut out once the list records a good entry | list cases 17, 24 |
| A document can be taken off the list, and a list can be closed | list cases 28 to 31 |
| It comes from the DID the reader expects, also for a picture | cases 51 to 53 |
| The same with a DID that holds no web address (`did:vh`) | did:vh cases 01, 14, 17 |

It works with post-quantum signatures (ML-DSA) and with Ed25519. The checker is
written in Rust, never uses the network, and also builds for WebAssembly.

## See every test case

You need [rustup](https://rustup.rs). It installs the right Rust version itself.

```sh
cargo run -p vh -- test
```

It prints every case with the expected and the actual answer. A case that is
not solved says **OPEN**. It never counts as passing. Of the 57 cases, 54 pass
and 3 are open. Three more folders run the same way:

```sh
cargo run -p vh -- test address-cases   # 36 cases: 31 pass, 5 are open
cargo run -p vh -- test list-cases      # 39 cases: 35 pass, 4 are open
cargo run -p vh -- test did-vh-cases    # 20 cases: 19 pass, 1 is open
```

## The five questions

The checker answers each one on its own: **yes**, **no** or **can't tell**,
with a reason. It also shows what its answer relied on: the newest DID and list
entries it used, and what confirmed the file.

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
approvals are used. If the DID names a list, add `list.jsonl` and
`list-witness.json` too. Then:

```sh
cargo run -p vh -- check path/to/document.md
cargo run -p vh -- check path/to/document.md --date 2025-04-01
cargo run -p vh -- check path/to/document.md --want 1.0 --json
```

Add `--did` to say which DID you expect. A file that isn't text, such as a
picture, can be checked this way too. `--help` lists the other options. The tool
never uses the network.

The exit status gives one result, for use in scripts:

| Status | Meaning |
|---|---|
| 0 | Yes: a true copy, from a DID that is shown, and the version you asked for |
| 1 | No |
| 3 | Can't tell |
| 2 | The check could not run |

If you didn't ask for a version or a date, "can't tell" about the latest version
still gives 0. Saved files can never show that nothing newer exists.

## Check at the publisher's address

Saved files are often enough. For more, `--at-address` also asks: does the
publisher's own address hold this file?

1. The document's text names its DID, its history and, optionally, the
   history's address.
2. The DID gives the website. A history address outside it is refused.
3. You fetch the DID history, the document history and the list, if there is one,
   from there into a folder.
4. If the address doesn't hold this exact file, the publisher is **can't tell**,
   unless document approvers or the list confirm it.

```sh
cargo run -p vh -- check path/to/document.md --at-address path/to/fetched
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
cargo run -p vh -- check path/to/document.md --saved path/to/saved --confirm
```

`--saved` is a folder with `did.jsonl`, `doc.jsonl` and `doc-witness.json`.
`--confirm` asks for more than the signing keys. If the DID names no approvers,
nothing changes. If it names a list, the list's endorser counts instead. See [how a DID names
them](OPEN-QUESTIONS.md#approvers-named-in-the-did).

## Use a signed list

A list is a history of its own, with its own type, `list-vh`, and its own keys. It names each document by its
permanent ID, which is fixed by the document's first entry. Every later key
follows from that entry, so the list doesn't change when a document or its keys
do.

- **It needs an endorser.** Nobody can add a document alone. The endorser can be
  inside the organization, such as records management or information security, or
  outside it, such as an auditor. It should not be the group that asks to publish,
  or the team that holds the signing keys.
- **It can record a good entry of a document's history,** a checkpoint. Do this
  regularly, and at once if a key may be stolen. A copy with another entry in its
  place is then refused. Copies saved earlier stay good.
- **A version it records needs no website.** A saved copy of it can be confirmed.
- **It can take a document off,** and it can be closed. Versions it stood behind
  before then stay good, with a warning.
- **Name it first.** The DID should name its list before it lists any key. A
  publisher that starts without a list can still add one later. An old copy of its
  DID history can then hide the list.

The checker can only see that the endorser's key is a separate one. Keeping it with
a different person is up to the organization's policy.

See [how a DID names its list](OPEN-QUESTIONS.md#a-signed-list-of-documents).

## Use a did:vh DID

A `did:webvh` DID holds a web address. A `did:vh` DID is only an identifier, so it
stays the same when a publisher moves to another website. Both keep the same kind
of history, and the keys, approvers and list work the same way with either.

- **`did:webvh` is the default,** because readers can check at the address it gives.
- **With `did:vh`, no website confirms a document.** It is confirmed only through [approvers](#approvers-if-the-publisher-wants-them) or a [signed
  list](#use-a-signed-list). Without a list, document approvers are strongly recommended.

The reader needs the DID's history from somewhere, such as a copy sent with the
document. See [what the tests
show](OPEN-QUESTIONS.md#didvh-a-did-with-no-web-address).

## The rules for the first entry

This is decided: the DID comes before the document. Without a list, the DID must
already list the key that signs the history's first entry. No later entry can take over a history
started with an unlisted key. "First" goes by the signers' own claimed dates.

Two more rules are provisional. The first entry fixes the publisher, so a later
entry can't name another DID. It must also cite the exact version of the DID, which
shows the order without trusting a date. A history whose first entry cites none
gets **can't tell**.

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
- **Others can be required to approve.** A DID approver agrees to changes to
  the DID. An endorser agrees to documents going on a list. The VH drafts call both
  *witnesses*, so the file names here do too.

This repository tests three more: the [check at the publisher's
address](#check-at-the-publishers-address), [optional
approvers](#approvers-if-the-publisher-wants-them) for documents, and a [signed
list](#use-a-signed-list).

## Known limits

In saved files alone, a false version signed with a stolen key can look genuine,
because dates are the signer's own claims. The address check stops that, unless
the website is broken into too. Approvers stop that as well, unless enough of
their keys are also stolen.

A signed list stops it once the list records a good entry. Until then, a stolen
document key can still make a false version of a document on the list.

An old copy of the DID's history or the list can hide what was replaced or
recorded. A website that is broken into can show an old version as the newest.

Thirteen test cases cover these limits. They are marked OPEN, because the checker
gives the wrong answer.
[OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) has each case, and the other choices no
specification settles yet, such as how a document names its DID.

## What it does not tell you

- Who is behind a DID.
- Whether it is the DID you expected, unless you give it with `--did`.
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
| [`did:vh` 1.0](https://github.com/decentralized-identity/vhlog/tree/main/examples/didvh), as an example of VH Log | the same VH Log commit |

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
| `list-cases` | The same, for a DID that names a signed list. |
| `did-vh-cases` | The same, for a publisher whose DID is a `did:vh`. |
| `specification` | The draft specification, written in [Spec-Up](https://github.com/decentralized-identity/spec-up). |
| `site` | The web page: the goal, the open questions and a few cases. |

A `did:webvh` history is checked by `didwebvh-rs`. Signatures are checked by
`affinidi-data-integrity`. Both are pinned to 0.11.1. The VH Log, `doc-vh`
and `did:vh` rules are written in this repository.

## Test keys

**The test keys are made from fixed public labels. Anyone can recreate them.
Never use them for real.** The repository holds no other keys or secrets.

## Working on it

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p vh-core --target wasm32-unknown-unknown
cargo run -p vh-testgen -- --check   # do the saved test files match freshly made ones?
cargo run -p vh-testgen              # rewrites the four case folders (not the VH Log example)
```

Rewriting the test files changes the signatures in the `did:webvh` histories,
because the library signs with the time of day. `--check` leaves those out.

## The web page

```sh
cargo build -p vh --locked
npm ci --prefix specification
npm run render --prefix specification    # needs Node.js
python3 site/build.py    # writes target/site
```

Open `target/site/index.html` in a browser. The words are in `site/index.html`, and
the draft specification's are in `specification/spec`.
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
