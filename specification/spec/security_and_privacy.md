## Security and Privacy Considerations

*This section is non-normative.*

**What the link gives.** Changes to a recorded file or history show. Genuine old versions stay valid after keys are replaced. With a list, document keys can use VH Log pre-rotation in full, because the DID never has to reveal them, and another key in the DID cannot publish a document.

**Key management.** As with any system that relies on keys, publishers need strong policy, security and configuration. Signing keys belong off the web server. When a document key may be stolen, a publisher with a list records the last good entry with `includes`.

**Choosing a DID method.** With did:webvh, readers can check at the DID's web address. To pass that check, a thief with a stolen key must break into the website too. A did:vh DID holds no domain name, so it stays the same when a publisher moves to another website. A stolen document key is then enough to make a false version, unless the DID names approvers or a list records a good entry. A did:vh `heartbeat` limits how long an old copy of the DID history can hide a removed key.

**Known limits.** In thirteen test cases the checker's answer is wrong. They are marked open there:

| Situation | Cases |
|---|---|
| Saved files only: a stolen key signs a false version or document | T31, T33, L16 |
| An old copy of the DID history or the list hides a later change | T34, A27, A31, L18, L19, V06 |
| A website that is broken into serves old files as the newest | A18 |
| The website and a document signing key are both stolen | A17, L25 |
| The website, a signing key and enough approvers' keys are all stolen | A25 |

Theft of the list's own keys, and replacing a list, are untested.

**Privacy.** Histories are public and permanent, so `title` and `notes` should not hold personal data. A list shows every document registered on it.
