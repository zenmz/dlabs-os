# License lifecycle: issue, renew, revoke, migrate

State machine, per-action rules, migration anti-abuse, bundle delivery, backup, idempotency, fold (`License/LicenseFold`, `LicenseIssuanceService`, issuance journal). Data model: [`20-license-chain.md`](20-license-chain.md).

## State

```mermaid
stateDiagram-v2
    [*] --> Absent
    Absent --> Active: issue
    Active --> Active: renew
    Active --> Active: migrate
    Active --> Revoked: revoke / cascade
    Active --> Expired: local time > expiry
    Expired --> Active: renew
    Revoked --> Revoked: terminal
```

`Revoked` is terminal; a wrong revoke is fixed with a **new `license_id`** (reason `replacement`), not `unrevoke`. Device identity: `node_pubkey` (the iroh identity) rather than a hardware fingerprint, which is fragile because hardware detection changes often. Core is `lifetime` only; plugins/widgets may be `lifetime` or `subscription`.

## Issue

Payload: `payload_type: issue`, new `license_id`, `product_id`, `kind`, `node_pubkey` (buyer's current iroh identity), `issued_at`, `effective_expiry` (`null` = lifetime), `replaces_commitment: null`. Valid when: `license_id` unused; product/kind/term in issuer scope; buyer pubkey well-formed; quota available; chain continuous and not forked.

## Renew subscription

```text
payload_type: renew, license_id: existing, node_pubkey: same binding
replaces_commitment: current effective commitment
effective_expiry: max(current_expiry, issued_at) + purchased_term
```

- Lifetime cannot be renewed; no quota used.
- The issuer's cert must still scope the product; another reseller may renew only if product policy `cross_reseller_renewal=true` (default false).
- Future horizon is at most **400 days** from renew time (prevents forged decades-long licenses).
- Renew after expiry is allowed; the gap stays recorded.
- Renew needs the validated private payload; a public-only renew never extends validity.

## Revoke

```text
payload_type: revoke, license_id, replaces_commitment: current effective commitment
reason_code: "refund" | "fraud" | "duplicate" | "buyer-request" | "security" | "replacement"
node_pubkey: null
```

The original issuer revokes what it issued; an operational admin with `license.revoke.any` revokes all. Revoke never returns quota. Enforcement from the public feed: [`31-runtime-enforcement.md`](31-runtime-enforcement.md#revocation-enforced-from-the-public-feed).

## Migrate (reinstall / device change)

A reinstall makes a new pubkey; a `migrate` event to the new public key consumes no quota (same economic entitlement; buyers may move workstations).

1. New device builds a `MigrationRequest`: `license_id`, `old_node_pubkey`, `new_node_pubkey`, nonce + timestamp, new-node signature (proof of control), optional old-node signature, `order_ref`/manual info.
2. Sent to issuer/admin by direct P2P + relay; operator verifies identity/transaction manually.
3. Issuer publishes payload + event `action:"migrate"` (`node_pubkey: new`, `replaces_commitment: current`, `reason_code: "reinstall" | "device-replacement" | "key-loss"`).
4. The old binding is superseded atomically once the valid event arrives (propagation eventual); an online old device gets a warning via gossip.

Anti-abuse: 24 h cooldown per license; more than 3 migrations/90 days needs admin, not reseller; a reseller migrates only its own issued licenses; admin may migrate any after manual verification. Migrate needs the validated private payload.

## Delivery vs ledger publication

The issuer (1) publishes the event to the forest and (2) sends a `LicenseBundle` directly/via relay:

```text
LicenseBundle { event_envelope, private_license_payload, issuer_cert_chain,
  authorization_objects, relevant_governance_events, optional_checkpoint }
```

A complete bundle activates the buyer without waiting for forest sync; it is verified identically, not another trust path.

## Backup of private payloads

The ledger holds only salted commitments, so payloads cannot be rebuilt from the mesh. After import DMarket must: store the bundle encrypted in `license_bundle_vault`; offer an encrypted `*.dlabs-license-backup` export with a recovery passphrase; show a printable recovery code/order id; remind until one test-restore succeeds. The issuer keeps an encrypted approval journal + issued bundles; if a buyer loses device **and** backup, admin issues a replacement `license_id` after payment verification, and may revoke the old license if its commitment is in the journal.

## Idempotency and partial failure

Every mutation carries an idempotent **`request_id`** mapped by the issuer journal to exactly one event, recorded locally before broadcast.

- `issue`/`renew`/`revoke` from an order: `request_id = approval_id`.
- `migrate`: `request_id = hash(MigrationRequest)` (nonce + timestamp + license_id); no order needed.
- Journal stores `request_id -> (event_hash, sequence)` **before** publish.

Rules: signed but delivery failed -> resend the same bundle, never a second event. Delivered but gossip unconfirmed -> buyer can verify; issuer retries the same content-addressed key. Crash before signing -> repeat with the same `request_id`. Crash after signing -> journal finds the existing event by `request_id` instead of burning a new sequence/quota.

## Effective entitlement fold (`LicenseFold`)

For one `license_id`:

1. Take the valid `issue`; follow `replaces_commitment` linearly.
2. Two different successors: a governance cascade or operational-admin `revoke` wins; otherwise mark `license-level-fork`, quarantine both, admin issues a replacement `license_id` after audit (never an automatic pick, which would be one-sided in an ownership dispute).
3. Apply remaining renew/migrate/revoke, then governance cascade revoke.
4. Check product/node/expiry against runtime context.

`LicenseFold` accepts entries without payload; from those only **revocation** is read.

## Rejected alternatives

- **Hardware fingerprint as device identity** — fragile, hardware detection changes often.
