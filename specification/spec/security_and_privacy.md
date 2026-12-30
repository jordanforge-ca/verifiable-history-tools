## Security and Privacy Considerations

*This section is non-normative.*

The security and privacy considerations of VH Log [[spec:vhlog]] and doc-vh [[spec:doc-vh]] apply. In addition:

**What the link gives.** Changes to a recorded file or log show. Genuine old versions stay valid after keys are replaced. With a list, another key in the DID cannot publish a document.

**Pre-rotation.** VH Log recommends that a key that signs a log has no other use, such as being published in a `state` object. The base departs from this, because the DID must list a document key by the time it signs. With a list, the DID never has to reveal document keys, so each one stays hidden until it is used.

**Key management.** As with any system that relies on keys, publishers need strong policy, security and configuration. Signing keys belong off the web server. A publisher with a list should record a [[ref: checkpoint]] regularly, and at once if a document key may be stolen.

**Separate people.** A verifier sees only that an [[ref: endorser]] uses a separate key. Keeping that key with a different person is the organization's policy. The endorser can be inside the organization, such as records management or information security, or outside it, such as an auditor. It should not be the group that asks to publish, or the team that holds the signing keys. One group could be both [[ref: DID approver]] and endorser, but separate groups are safer.

**Choosing a DID method.** With did:webvh, readers can check at the DID's web address. To pass that check, a thief with a stolen key must break into the website too. A did:vh DID holds no domain name, so it stays the same when a publisher moves to another website. A stolen document key is then enough to make a false version, unless the DID names document approvers or a list has a checkpoint. A did:vh `heartbeat` limits how long an old copy of the DID Log can hide a removed key.

**Known limits.** In thirteen test cases the checker's answer is wrong. They are marked open there:

| Situation | Cases |
|---|---|
| Saved files only: a stolen key signs a false version or document | T31, T33, L16 |
| An old copy of the DID Log or the list hides a later change | T34, A27, A31, L18, L19, V06 |
| A website that is broken into serves old files as the newest | A18 |
| The website and a document signing key are both stolen | A17, L25 |
| The website, a signing key and enough document approvers' keys are all stolen | A25 |

A used list key that is stolen cannot add a document without the endorser *(L34)*. Theft of the list's unused next key together with the endorser's key, and replacing a list, are untested.

**Privacy.** Logs are public and permanent, so `title` and `notes` should not hold personal data. A list shows every document registered on it.
