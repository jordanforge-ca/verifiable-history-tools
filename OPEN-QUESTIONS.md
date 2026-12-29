# Open and decided questions

Three things no specification settles. One is decided: the DID comes before the
document. The other two are still open and have provisional rules, so the
checker can run and the tests can show what follows.

| Question | Status |
|---|---|
| 1. How does a document name its DID? | Open. Provisional choice. |
| 2. Who signs the first entry? | **Decided.** The DID comes first. |
| 3. A stolen old key that backdates | Open. Provisional behaviour. |

Each has one named rule in
[`crates/core/src/policy.rs`](crates/core/src/policy.rs).

## Question 1. How does a document name its DID?

**Provisional choice:** each version record has an extra `publisher` property.
`doc-vh` allows extra properties. No new VH Log parameter is added.

**What the tests show:**

- It works (cases 01 to 05).
- A valid `doc-vh` history need not have it. Then the answer is "can't tell"
  (case 24).
- The first entry fixes the publisher. A later record that names another DID is
  not from the publisher, even if that DID listed the key. The answer is "no",
  with a warning (case 18, and [address case 35](address-cases)). This rule is
  provisional. **It means a document can't move to another DID.** It must start a
  new history.
- Anyone can write any DID in their own history. The DID must also have listed
  the key, or the answer is "no" (case 16).

**Still open:** other tools will not know this property. A standard way to name
the DID is needed.

The check at the publisher's address also needs the DID in the document's own
text. For now that is a line starting `Published by: `. It is provisional too.

**It can cite a DID version.** `publisher` can end in `?versionId=…`, the way
`did:webvh` points to one version of a DID. That version must be in the DID
history and list the key that signs the entry. If not, the answer is "no"
([address cases 33 and 34](address-cases)). Citing is optional, so older
histories still work.

## Question 2. Who signs the first entry?

**Decided.** The DID comes before the document, so the link holds from the
first entry. A document that existed first would have an uncertain origin.

**The rule:**

- The DID must exist first.
- It must already list, under `assertionMethod`, the key that signs the
  document history's first entry.
- "Already" means in the DID document as it stood at the first entry's date.
  A DID entry with that same date and time counts. One second later does not.
- A key removed before that date does not count.
- No later entry can take over a history started with an unlisted key. Adding
  the key to the DID afterwards does not help. A second DID cannot adopt it.

The rule is `first_key_listed_before_history`.

**Dates are still the signer's own claims.** "Before" is checked against
claimed dates only. It does not show what really happened first. See
question 3.

**Citing the DID version helps with order.** Its identifier holds a hash, so
nobody can write it down before that DID version exists. The entry must have come
after it, whatever the dates say. It does not stop question 3: a thief can cite
an old DID version too.

**What this means in practice:**

- A publisher who starts a history with an unlisted key cannot repair it. They
  must start a new history, with a new identifier.
- VH Log never lets the first key sign again. So a publisher's DID must list at
  least two keys before the history starts: the first, and the next.
- If the DID history needed to check the first key is missing, the answer is
  "can't tell". The same goes for a DID history that ends before the first entry
  and never lists the key (case 49).

| Case | Situation | Publisher answer |
|---|---|---|
| 22 | The DID never lists the first key | no |
| 42 | The DID adds the first key later | no |
| 43 | The DID adds it at the same claimed time | yes |
| 44 | The DID adds it one second later | no |
| 45 | The DID is created after the first entry | no |
| 46, 47 | A second DID tries to take over | no |

## Question 3. A stolen old key that backdates

**A wrong "yes" here is not acceptable.** From saved files alone, no fix has been
chosen. The two sections after this one are a partial answer: [check at the
publisher's address](#checking-at-the-publishers-address), with [approvers named
in the DID](#approvers-named-in-the-did) as an optional extra.

A key is replaced. Later someone steals the old one. They sign an entry and
date it to when the key was still listed. The dates are only the signer's own
claims.

**Provisional behaviour:** answer from the signatures, and warn that the
checker cannot confirm when the entry was signed. **The warning does not solve
it.** These cases are OPEN:

| Case | What happens | Checker says | Right answer |
|---|---|---|---|
| 31 | A new version is added to a copy of the real history | yes | can't tell |
| 33 | A whole new document is made | yes | can't tell |
| 34 | A removed key is used, and the DID history given stops before the removal | yes | can't tell |

Case 34 needs no backdating. The entry carries its true date. The saved DID
history is simply old, and nothing in it shows that.

**What helps, but only sometimes:**

- Holding the genuine history too shows a fork (case 32). This does nothing for
  case 33.
- Holding a longer DID history shows the removal (cases 35 and 36). This does
  nothing for a backdated entry.

**One alternative, measured.** `vh check --backdating-rule
distrust-replaced-keys` answers "can't tell" to question 3 whenever the DID no
longer lists the key.

- It fixes cases 31 and 33.
- It does **not** fix case 34.
- It turns nine genuine "yes" answers into "can't tell" (cases 02 to 05, 08,
  13, 23, 27 and 28). Replacing keys would undo the history.
- It changes question 3 only. Question 4 still says "yes" in cases 31 and 33.

So it is not the default.

**Ideas not built or tested here.** They need evidence of *when* an entry
existed, from someone other than the signer:

- a timestamp from a trusted time service, or a public log;
- a separate signed list of documents, kept up to date by the publisher;
- a DID history entry that records the document history's latest `versionId`;
- witnesses on the document history who check dates, or a watcher that keeps
  copies.

The checker takes extra evidence as a list (`Evidence` in
[`check.rs`](crates/core/src/check.rs)). A new kind can be added without
changing how the checker is called. A backdating rule gets to read it.

## Checking at the publisher's address

`vh address` is one partial answer to question 3. The DID gives the publisher's
address, and the tool asks whether that address holds this exact file. The steps
are in the [README](README.md#check-at-the-publishers-address).

| What the thief has | A false copy is confirmed? | [Case](address-cases) |
|---|---|---|
| No key | no | 05 |
| A stolen old key | no | 06, 07, 08 |
| The signing key in use now | no | 09 |
| The website, but no key | no | 11 |
| The website **and** a signing key | **yes. Not solved without approvers.** | 17 |

So a publisher should keep its signing key off its web server.

**What it costs:** without approvers, a genuine copy is not confirmed when the
address can't be reached (case 03).

**Also not solved:** a website that is broken into can serve old files. An old
version then looks like the newest (case 18).

**The history's address (provisional).** The document's text can hold a line
starting `History address: `. It must be under the address the DID gives, or the
file is not confirmed (case 36). Otherwise a false copy could send the reader
anywhere. Without the line, the tool looks at every history in the folder it is
given.

**Left out:** fetching. The tool reads files you fetched. It can't tell how old
they are.

## Approvers named in the DID

An optional addition to the check above. **The name and the shape are made up
here.** No specification has them.

The DID document holds a service like this. `witness` has the same shape as VH
Log's own `witness` parameter. Each `id` is the hash of an approver's key.

```json
{
  "id": "#document-approvers",
  "type": "DocumentApprovers",
  "serviceEndpoint": "https://publisher.example/",
  "witness": {
    "threshold": 2,
    "witnesses": [{ "id": "Qm…" }, { "id": "Qm…" }, { "id": "Qm…" }]
  }
}
```

**The rule:**

- If the DID names approvers, a file is confirmed only when enough of them have
  approved it. The address alone is not enough.
- Enough approvals confirm it even when the address can't be reached. They don't
  show whether it is the newest version.
- An approval of one entry covers every entry before it.
- The approvers in the **newest** DID version count, whatever date the document
  claims.
- If the DID names no approvers, nothing changes.
- If the approvers can't be read, nothing is confirmed (case 32).

| What happens | A false copy is confirmed? | [Case](address-cases) |
|---|---|---|
| The website and a signing key are taken | no | 22 |
| One approver's key is taken too, and used twice | no | 23 |
| The approvals are from keys the DID doesn't name | no | 24 |
| Two approvers' keys are taken too | **yes. Not solved.** | 25 |
| Two replaced approvers' keys are taken | no | 26 |
| The same, and an old DID history hides the change | **yes. Not solved.** | 27 |
| The false version is dated before the DID named approvers | no | 30 |
| The same, and an old DID history hides the approvers | **yes. Not solved.** | 31 |

So a DID should name its approvers from its very first entry. Case 31 is then
not possible.

**What it costs:**

- A genuine new version is not confirmed until enough approvers sign (case 21).
- After approvers are replaced, the new ones must approve the newest version of
  each document (cases 28 and 29).

**`vh check` does not use this rule.** It answers from the signing key, and warns
with `approvers-not-checked` when the DID names approvers.

# When the DID history given is out of date

This is not an open question. It is how the checker answers, and what it costs.

A saved DID history may stop before the document entry it is used to check. If
it does not list the signing key, the answer depends
on what it does show:

| The DID history given | Answer | Case |
|---|---|---|
| never lists the key, and goes past the entry's date | no | 16 |
| never lists the key, and ends before the entry's date | can't tell | 48, 49, 50 |
| listed the key, then removed it before the entry's date | no | 35, 36 |
| adds the key only in an entry that is refused, then ends | can't tell | 20, 30 |

- The DID may have added the key later, so a "no" could be wrong. The checker
  warns with `did-history-ends-before-entry`.
- **The cost:** a false claim dated after the DID history ends also gets "can't
  tell" (case 50). From the saved files it looks the same as a genuine version.
  It never gets a "yes". A newer copy of the DID history settles it.
- A removed key gets "no". A DID could list a removed key again later. The
  checker does not allow for that unless the DID history given shows it.
- If the key **is** still listed where the DID history ends, the answer is "yes"
  with the same warning. That is case 34, which is not solved.
