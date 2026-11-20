# Replication, forks, authority events, verification

`LicenseStore`, wire/catch-up, fork policy, `AuthorityEvent` forest, checkpoints, ingest steps (`app/Licensing/Store/`, `Verifier/ForkDetector`). Data model: [`20-license-chain.md`](20-license-chain.md).

## `LicenseStore` (dedicated, append-only, validated)

Topic: `sha256("dlabsos-license-forest-v1:" || network_id)` (`LicenseTopic`). Backing store (file or SQLite) is an implementation choice; the wire contract is fixed.

```text
event:{event_hash}               = {public_event, signature}
tip:{issuer_pubkey}:{event_hash} = sequence
cert:{cert_hash}                 = signed cert envelope
authority:{event_hash}           = signed authority event
checkpoint:{checkpoint_hash}     = signed checkpoint
```

- No delete wire operation; size/schema/network/hash/signature/cert checked **before** persist.
- Unknown parent/ref goes to a bounded separate quarantine; duplicate hash is idempotent; per-peer rate/storage cap + invalid-score.
- Live gossip reuses the iroh topic; catch-up ALPN exchanges `(hash, parent, sequence)` inventory and requests missing objects (no Automerge snapshot merge). Invalid objects never enter inventory.
- No mutable `head:{issuer}`: heads are computed from the valid graph; with a fork both stay visible.
- Content addressing is safe: writers never write the same key with different bytes, events are never updated (correction/revoke = new event), no LWW/tombstone.

## Fork detection and policy

A fork is `same issuer_pubkey + same sequence + different event_hash`, or two children of one `prev_event_hash`. `ForkDetector` detects equivocation only; it does not choose a branch (same contract as kernel `feed()`, [`../50-workspace/70-p2p/50-feed.md`](../50-workspace/70-p2p/50-feed.md)).

1. Mark the issuer `forked`.
2. Events on both branches from the fork point are **quarantined** for new entitlements.
3. Entitlements from the prefix before the fork stay valid.
4. Admin/root revokes the cert and audits manually.
5. No automatic branch choice.

A node that saw one branch cannot know of the fork (eventual-consistency limit); quota bounds the blast radius.

## Authority events

Cert/top-up/cascade/rotation operations use `AuthorityEvent`, also per-authority with no global sequence. The root council is one logical authority; each operational signer is another.

```text
AuthorityEvent { action: "cert-issue" | "cert-revoke" | "quota-topup"
                       | "quota-adjustment" | "cascade-revoke" | "root-rotate",
  authority_id,              // root:epoch{N} or signer cert id
  authority_pubkey | null,   // null = logical root council
  authority_sequence, prev_authority_hash, payload, root_epoch }
```

Root operations carry threshold root signatures; delegated ones carry signer signature + cert capability. Content-addressed, fork-intolerant per `authority_id`.

- `authority_id` = `signer_cert_id` (operational/reseller-topup) or `root:epoch{N}`. First event: sequence 1, `prev_authority_hash=null`.
- **Root genesis:** first `root:epoch{N}` event is valid only if `root_epoch` matches the active `RootPolicy` and carries its threshold. `root-rotate` is the terminal event of the old epoch (references the old policy hash, [`10-trust-chain.md`](10-trust-chain.md#rootpolicy)) and opens `root:epoch{N+1}`; two active epochs without it are rejected.
- **Signer genesis:** valid only after its `cert-issue` verified; earlier events wait in quarantine.
- **Governance fork:** same `authority_id` + sequence + different hash (or two children of one `prev_authority_hash`) = fork evidence; quarantine, root council resolves.
- `cert-revoke` carries `last_valid_issuer_sequence` (optional `last_valid_issue_counter`); later events of that cert are rejected even with a backdated `issued_at`. Fork branches near the cutoff go to `cascade-revoke`. `isRevoked()` covers `cert-revoke` per `cert_id` only.

## Authorization refs

A reseller issue points to hashes, e.g. `[hash(ResellerCert quota=50), hash(QuotaTopup +25), ...]`. `QuotaVerifier`: refs exist and are valid, all for the same `issuer_cert_id`; effective quota = base + unique top-ups; `issue_counter <= effective quota`. Out-of-order events are **quarantined** until every parent, cert and ref is available.

## Checkpoints and anti-rollback

Each node stores highest verified `(issuer, sequence, event_hash)` and `(authority_id, sequence, event_hash)`, latest signed-event time, and fork evidence. `CheckpointBuilder` checkpoints are a bootstrap/audit optimization, not consensus:

```text
LicenseCheckpoint { generated_at, authority_heads, issuer_heads,
                    merkle_root_of_events, signer_cert_id, signature }
```

A local head going down raises an alarm (`RollbackDetectedException`). A checkpoint never removes the need to verify the chain from it to head.

## Ingest verification

Public events (`LicenseIngestPipeline`/`AuthorityIngestPipeline`, reuse `Verifier\*`):

1. Strict parse + canonical re-encode.
2. Network/schema/object/domain.
3. Recompute `event_hash`, verify signature.
4. Issuer cert chain + publicly checkable capability/time.
5. Resolve parent; sequence/prev/counter continuity.
6. Fork detection.
7. Authorization refs and quota.
8. Persist as `valid`/`quarantined`/`invalid`.

Private payload / `LicenseBundle`:

1. Recomputed salted `license_commitment` equals the public event's.
2. Product/kind/term vs issuer cert + ProductDefinition.
3. `license_id`, node binding, expiry, `replaces_commitment`.
4. Run the lifecycle state machine.
5. Emit status. Only a valid public-event + private-payload pair yields an entitlement; a public revoke/cascade targeting a local commitment still deactivates without a new private payload.

## Rejected alternatives

- **Raw CRDT DocStore (`ctx.p2p.doc()`) as the ledger** — the generic doc implementation persists and merges before any domain verifier can reject, and tombstones are legal, so a foreign peer could delete visibility of valid events or pollute storage permanently.
- **Longest-chain-wins for forks** — exploitable by whoever copies a key; policy is suspension from the fork point plus manual audit.
