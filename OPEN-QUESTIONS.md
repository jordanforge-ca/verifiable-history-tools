# Open and decided questions

A document, its verifiable history and a DID already work together: see [what
works today](README.md#what-works-today). This page covers what the
specifications leave open when they are joined.

There are four questions. One is decided: the DID comes before the document. The
others have provisional rules, so the checker can run and the tests can show what
follows.

| Question | Status |
|---|---|
| 1. How does a document name its DID? | Open. Provisional choice. |
| 2. Who signs the first entry? | **Decided.** The DID comes first. |
| 3. When was an entry really signed? | Open. Partly answered by a check at the publisher's address. |
| 4. How does a DID say which documents are its own? | Open. Two levels are built: its keys, or a signed list. |

The first three each have one named rule in
[`crates/core/src/policy.rs`](crates/core/src/policy.rs). The fourth is in
[`crates/core/src/list.rs`](crates/core/src/list.rs).

## Question 1. How does a document name its DID?

**Provisional choice:** each version record has an extra `publisherDid` property.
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

**It can cite a DID version.** `publisherDid` can end in `?versionId=…`, the way
`did:webvh` points to one version of a DID. That version must be in the DID
history and, without a list, must list the key that signs the entry. If not, the
answer is "no" ([address cases 33 and 34](address-cases)). The first entry must
cite one. If it doesn't, the answer is "can't tell" (case 54).

## Question 2. Who signs the first entry?

**Decided.** The DID comes before the document, so the link holds from the
first entry. A document that existed first would have an uncertain origin.

**The rule, for a DID that names no list:**

- The DID must exist first.
- It must already list, under `assertionMethod`, the key that signs the
  document history's first entry.
- "Already" means in the DID document as it stood at the first entry's date.
  A DID entry with that same date and time counts. One second later does not.
- A key removed before that date does not count.
- No later entry can take over a history started with an unlisted key. Adding
  the key to the DID afterwards does not help. A second DID cannot adopt it.

The rule is `first_key_listed_before_history`.

**For a DID that names a list,** the first entry must still cite a DID version, so
the DID exists first. An entry dated before that version has a wrong date, and gets
a warning (list case 14). The DID's keys don't matter. The list names the document instead: see [a signed list of
documents](#a-signed-list-of-documents).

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
- Only the first entry's key must be listed before the history starts. VH Log
  never lets that key sign again, so later entries need other keys. The DID must
  list each one by the time it signs, and can add it later (case 01).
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

## Question 3. When was an entry really signed?

Every date in these histories is the signer's own claim. That is enough while
keys are well looked after. It matters when a key is replaced and the old one is
later stolen: the thief can sign an entry and give it an earlier date.

**There are three partial answers, all built here:** [check at the publisher's
address](#checking-at-the-publishers-address), and, as optional extras,
[approvers named in the DID](#approvers-named-in-the-did) and [a signed list of
documents](#a-signed-list-of-documents).

**From saved files alone it is still open.** The checker answers from the
signatures and warns that it cannot confirm when the entry was signed. A wrong
"yes" is not acceptable, and **a warning does not solve it**, so these cases are
OPEN:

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
- It turns ten genuine "yes" answers into "can't tell" (cases 02 to 05, 08,
  13, 23, 27, 28 and 53). Replacing keys would undo the history.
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

## Checking at the publisher's address

The DID gives the publisher's address. `vh check --at-address` asks whether that address
holds this exact file. The steps are in the
[README](README.md#check-at-the-publishers-address).

Case numbers here and in the next section are in [address-cases](address-cases).

**What it adds:**

- It confirms that the publisher's own address holds the file (case 01).
- It shows whether a newer version is there (case 02).
- A signing key alone, old or in use now, can't pass off a false copy (cases 06
  to 10).
- Breaking into the website without a signing key doesn't work either (case 11).

**What it costs:** without approvers, a genuine copy is not confirmed when the
address can't be reached (case 03).

**Its limits:**

- Someone who has the website **and** a signing key can pass off a false copy
  (case 17, OPEN). Keep signing keys off the web server, or name approvers.
- A website that is broken into can serve old files. An old version then looks
  like the newest (case 18, OPEN).

**The history's address (provisional).** The document's text can hold a line
starting `History address: `. It must be under the address the DID gives, or the
file is not confirmed (case 36). Otherwise a false copy could send the reader
anywhere. Without the line, the tool looks at every history in the folder it is
given.

**Left out:** fetching. The tool reads files you fetched. It can't tell how old
they are.

## Approvers named in the DID

Optional, and only for a DID that names no list. **The name and the shape are made up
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

- If the DID names approvers, the answer is "yes" only when enough of them have
  approved it. The address alone is not enough.
- Enough approvals confirm it even when the address can't be reached. They don't
  show whether it is the newest version.
- An approval of one entry covers every entry before it.
- The approvers in the **newest** DID version count, whatever date the document
  claims.
- If the DID names no approvers, nothing changes.
- If the DID also names a list, these approvers are not used, and the checker warns
  ([list case 38](list-cases)). The list has endorsers.
- If the approvers can't be read, nothing is confirmed (case 32).

**What it adds:**

- A saved copy can be confirmed for as long as its files are kept, with no
  website (case 20).
- No single key can publish a version. Taking the website and a signing key is
  not enough (case 22), nor is one approver's key as well (case 23).
- Approvers can be replaced. Their old keys stop counting (case 26).
- Approvers can be added later. The rule then covers every version, whatever its
  date (case 30).

**What it costs:**

- A genuine new version is not confirmed until enough approvers sign (case 21).
- After approvers are replaced, the new ones must approve the newest version of
  each document (cases 28 and 29).

**Its limits:**

- Someone with the website, a signing key and enough approvers' keys can pass off
  a false copy (case 25, OPEN).
- An old DID history can hide that approvers were replaced (case 27, OPEN), or
  that the DID names any (case 31, OPEN). A DID that names its approvers in its
  very first entry is not open to the second.

**The rule always applies,** with saved files too ([test cases 55 and
56](test-cases)).

## A signed list of documents

**Question 4. How does a DID say which documents are its own?**

In the base, any key under `assertionMethod` can publish a document. That is
simple, and enough for one document. It has two costs as documents grow in number.
A key listed for some other purpose can publish too, and each new document key
needs a change to the DID.

The second level is a signed list. **The names and the rule are made up here.** No
change is needed to DID Core, did:webvh or VH Log.

The DID names one list, by its permanent ID:

```json
{
  "id": "#documents",
  "type": "DocumentList",
  "serviceEndpoint": {
    "log": "list-vh:Qm…",
    "src": "https://publisher.example/list"
  }
}
```

This follows the `whois` example in VH Log. The list is a VH Log of its own kind,
`list-vh`, so a `doc-vh` tool can't mistake it for a document. Its entries name
documents by their permanent IDs:

```json
{ "publisherDid": "did:webvh:Qm…", "records": [{ "log": "doc-vh:Qm…" }] }
```

A later entry can record a good entry of that document's history, a checkpoint. A
publisher should do this regularly, and at once if a key may be stolen:

```json
{ "publisherDid": "did:webvh:Qm…", "records": [{ "log": "doc-vh:Qm…", "includes": "3-Qm…" }] }
```

`"withdrawn": true` in a record takes the document off the list for good.

**The rule:**

- If the newest DID version names a list, a document counts only if the list names
  it. The document's keys need not be in the DID.
- The document's first entry must still cite a version of the DID.
- Every entry of the list needs an endorser, and the endorser's key must not sign the
  list too. If not, the list confirms nothing (cases 36 and 37). The checker sees
  only keys. Who holds them is the organization's policy.
- A checkpoint covers its entry and all before it. A copy with a different entry in
  its place is refused from there on.
- After a document is withdrawn, only versions that a checkpoint covers still count,
  with a warning (cases 28 and 29).
- After a list is closed, or misses an entry its heartbeat promised, it vouches for
  nothing dated later. Older versions still count, with a warning (cases 30 to 33).
- A publisher that starts with a list names it in the DID before listing any key.
- If the list is missing, broken, or was forked, the answer is "can't tell". The
  checker never falls back to the DID's keys.
- If the DID names no list, nothing changes.

Case numbers here are in [list-cases](list-cases).

**What it adds:**

- New versions and new keys need no change to the DID or the list (cases 02 and
  03). The next key stays hidden until it signs.
- Another key in the DID can't publish a document (case 08).
- Every change to the list needs an endorser. An entry without that signature does not
  count (case 10). This is VH Log's own `witness` rule. A stolen list key that was
  already used can't add a document (case 34).
- Recording a good entry shuts out a stolen used key (cases 17 and 24).
- A saved copy of a recorded version is confirmed without the website (case 21).

**What it costs:**

- Readers must keep one more file (case 11).
- A document that isn't on the list gets "can't tell", not "no". It may only be
  missing from an old copy of the list (case 09).
- A history saved before the first checkpoint is not enough once there is one
  (case 07). Later checkpoints take nothing away (case 27).
- Someone else must hold the endorser's key.
- A publisher that adopts a list must put its earlier documents on it.

**Its limits:**

- A stolen used key can rewrite the version it once signed, until the list records
  a good entry (case 16, OPEN). An old copy of the list hides that record (case 18,
  OPEN).
- A thief with the website and a document's next, unseen key can add a version
  (case 25, OPEN). A document whose own history needs an approver is not open to
  this (case 26).
- A publisher that moves up from the base has already listed keys in its DID. An old
  DID history from that time hides the list (case 19, OPEN). The checker warns of it
  (case 39). A DID that names its list first is not open to this (case 35).
- Not tested: theft of the list's next, unseen key together with the endorser's key,
  and replacing a list.

**Still open:**

- Should there be a middle step, where the DID names one document's ID directly?
  Another listed key could not publish then, with no extra file. The DID would
  change for each new document. The checker does not support this.
- Which specification should define the service type, the list and the rule?
- Does withdrawing a document cancel its earlier versions, or only stop new ones?
  Today a version that a checkpoint covers stays good, and the rest are "can't
  tell".
- How should a document be handed to another DID?

## did:vh, a DID with no web address

A publisher can use a `did:vh` DID in place of a `did:webvh` one. Its history is a
VH Log, as a document's is. The checker looks at the `method` in the first entry of
the DID history to know which rules apply.

Case numbers here are in [did-vh-cases](did-vh-cases).

**What stays the same:** the rules for keys (cases 01, 02, 04 and 05), citing a DID
version (01 and 14), approvers for the DID (09 and 10), the signed list (14 and
15), and approvers for documents (17 to 19).

**What it adds:** the DID holds no domain name, so it stays the same when the
publisher moves to another website (case 03).

**What it costs:**

- **No website can confirm a file** (case 16). The DID doesn't say which website is
  the publisher's, and `did:vh` says that a location proves nothing about who
  controls the DID. So files from a website count the same as saved ones, and a
  `History address: ` line in the document is ignored.
- **Nothing shows that a version is the newest** (case 17). A history can still show
  that it isn't (case 18).
- **A thief doesn't need the website.** A stolen signing key is enough, unless the
  DID names approvers (case 19) or its list records a good entry.

**An old copy of the DID history** can hide that a key was removed (case 06, OPEN),
as in test case 34.

**A heartbeat stops that.** VH Log lets a DID promise a new entry at least once in
every period. If the DID history given has none by then, it can't vouch for anything
dated later (case 13). Genuine versions dated earlier still count, years later, with
the warning `did-heartbeat-missed` (case 12). It doesn't stop a backdated entry, or
show that approvers or a list were replaced.

**Not tested with `did:vh`:** backdated entries, watchers, and Ed25519 keys. The
checker does not read the heartbeat of a `did:webvh` DID.

# When the DID history given is out of date

This is not an open question. It is how the checker answers for a DID that names no
list, and what it costs.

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
