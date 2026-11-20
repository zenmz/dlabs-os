# Licensing design invariants

Hard rules. If an implementation contradicts one, the implementation is wrong. Cross-vertical invariants: `plugins/DMarket/docs/05-cross-vertical-invariants.md`.

## 1. Trust and signatures

- Every signed object carries `schema_version`, `object_type`, `network_id`, `key_id` and a domain-separation tag; signed bytes use one canonical serialization.
- Root governance is M-of-N. Root, operational signer, reseller, release signer, P2P identity and encryption keys are all separate.
- A non-root issuer's license carries the full cert chain to the trusted root set.
- Expired/revoked certs cannot issue new events; history issued while valid survives unless an explicit cascade revoke removes it.

## 2. Device binding and entitlement

- One active entitlement points to exactly one `node_pubkey` (the iroh identity, not a hardware fingerprint).
- Core is `lifetime` only; plugins/widgets may be `lifetime` or `subscription`.
- A subscription is active while `effective_expiry > local clock` and not revoked. No trusted time: the clock is fenced by the high-water mark of the latest signed event plus rollback tolerance; beyond it the status is `clock-suspicious`, never automatically active ([`31-runtime-enforcement.md`](31-runtime-enforcement.md#clock-handling)).
- Migration deactivates the old binding atomically in the state machine (propagation eventual).

## 3. Ledger and canonicality

- Raw CRDT/DocStore never holds the authoritative ledger/catalog. A dedicated store validates before persist and is append-only.
- Gossip/ALPN/catch-up are transport only; arrival order never decides validity.
- Each issuer has its own chain `(issuer_key_id, sequence, prev_hash)`; event keys are content-addressed (`event:{hash}`) and immutable.
- Two different events with the same issuer + sequence = **fork evidence**, never last-write-wins.
- A stale node fails closed for privileged actions (issue/renew/migrate/top-up); reading an existing entitlement may use the cache with a freshness label.
- Unknown schema/algorithm/network is rejected.

## 4. Reseller quota

- Enforced by the domain verifier, not the UI. `issue` consumes one unit; `renew` of the same entitlement and `migrate` none.
- Two active entitlements for one `license_id` are forbidden.
- Top-up only from root governance or an operational signer whose cert grants `reseller.topup`; a reseller never raises its own quota or widens its scope.

## 5. Revoke and history

- Revoke is a new event; old events are never deleted/overwritten. Reseller revoke is non-cascade by default.
- Cascade is valid only when root governance / an authorized operational signer signs an explicit scope.
- An individual revoke beats renew/migrate with an older sequence; events after a revoke need an explicit privileged `restore` (deferred in v1).

## 6. Order and privacy

- Orders and license delivery go P2P direct/relay encrypted; never broadcast to a global ledger topic.
- The public ledger never holds names, addresses, transfer proofs, machine-id, passphrase hints, buyer `node_pubkey`, `license_id`, or the product bought; public events carry only an opaque salted commitment.
- Payment proof is an operator-local log; the private payload holds at most `order_ref_hash`. Price/payment notes are not part of the entitlement.

## 7. Key storage ([`11-key-protection.md`](11-key-protection.md))

- Issuer private keys are never plaintext on disk; machine-id is not a secret.
- KDF is memory-hard (`Argon2id`), salted, parameters in the envelope, then AEAD with associated data binding key role/network.
- Backup/restore and rotation are tested before an issuer may sell.
- A root share never sits on the same daily-use laptop as an operational signer.

## 8. Runtime enforcement

- Authoritative verification runs in the local verifier (`App\Licensing\Runtime\*`), not only UI conditions; premium plugins never decide from a frontend flag alone.
- `unknown` status or an unavailable verifier fails closed for premium features, and the UI explains the cause and recovery path.
- Trial is explicit policy, never an automatic fallback from verification errors.

## 9. Package supply chain

- A reseller never signs or modifies a release package.
- Every artifact matches a `PackageRelease` signed by a separate release key whose cert chains to the `RootPolicy`.
- Install never runs before hash, signature, product id, version, platform and compatibility pass; transport/mirrors are untrusted.
- DMarket itself is protected, free and always available for recovery.
