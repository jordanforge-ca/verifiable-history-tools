# Open and decided questions

Three things no specification settles. One is now decided. Two are still open.

| Question | Status |
|---|---|
| 1. How does a document name its DID? | Open. Provisional choice. |
| 2. Who signs the first entry? | **Decided.** |
| 3. A stolen old key that backdates | Open. Provisional behaviour. |

Each has one named rule in
[`crates/core/src/policy.rs`](crates/core/src/policy.rs).

# Decided

## Question 2. Who signs the first entry?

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

**What this means in practice:**

- A publisher who starts a history with an unlisted key cannot repair it. They
  must start a new history, with a new identifier.
- VH Log never lets the first key sign again. So a publisher's DID must list at
  least two keys before the history starts: the first, and the next.
- If the DID history needed to check the first key is missing, the answer is
  "can't tell".

| Case | Situation | Publisher answer |
|---|---|---|
| 22 | The DID never lists the first key | no |
| 42 | The DID adds the first key later | no |
| 43 | The DID adds it at the same claimed time | yes |
| 44 | The DID adds it one second later | no |
| 45 | The DID is created after the first entry | no |
| 46, 47 | A second DID tries to take over | no |

# Still open

**Nothing in this part is decided.**

## Question 1. How does a document name its DID?

**Provisional choice:** each version record has an extra `publisher` property.
`doc-vh` allows extra properties. No new VH Log parameter is added.

**What the tests show:**

- It works (cases 01 to 05).
- A valid `doc-vh` history need not have it. Then the answer is "can't tell"
  (case 24).
- A later record may name a second DID. The checker accepts it if that DID
  listed the key, and warns that the publisher changed (case 18).
- Anyone can write any DID in their own history. The DID must also have listed
  the key, or the answer is "no" (case 16).

**Still open:** other tools will not know this property. A standard way to name
the DID is needed.

## Question 3. A stolen old key that backdates

**A wrong "yes" here is not acceptable. No fix has been chosen.**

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
- a DID history entry that records the document history's latest `versionId`;
- witnesses on the document history who check dates, or a watcher that keeps
  copies.

The checker takes extra evidence as a list (`Evidence` in
[`check.rs`](crates/core/src/check.rs)). A new kind can be added without
changing how the checker is called. A backdating rule gets to read it.
