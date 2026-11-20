# LicenseChain: per-issuer forest, payload, event, sequence

Data model of the license ledger (`app/Licensing/License/`, `Verifier/ChainVerifier`). Storage/forks: [`21-replication-and-verification.md`](21-replication-and-verification.md); quota: [`22-reseller-delegation.md`](22-reseller-delegation.md); lifecycle: [`23-license-lifecycle.md`](23-license-lifecycle.md).

## Forest of per-issuer chains

Each issuer (operational admin, each reseller) writes its own hash chain, single-writer normally. No global order or consensus; each issuer keeps its local ordering consistent. Entitlement state is a deterministic fold ([`23-license-lifecycle.md`](23-license-lifecycle.md#effective-entitlement-fold-licensefold)) over the private payloads this node holds plus the valid public events that commit/replace them; validity is checked deterministically (signature, parent chain, quota, validity window), not inferred from sync propagation.

```mermaid
graph LR
    subgraph Ops["operational-admin"]
      O1["seq 1"] --> O2["seq 2"] --> O3["seq 3"]
    end
    subgraph R1["reseller-A"]
      A1["seq 1"] --> A2["seq 2"]
    end
    subgraph R2["reseller-B"]
      B1["seq 1"] --> B2["seq 2"]
    end
```

## Public event vs private payload

The mesh needs sequence, issue counter, forks and revoke targets, not the buyer node key or product. So an entitlement splits into a private `LicensePayload` (sent to buyer/admin in a `LicenseBundle`, never on the public feed) and a public `IssuerEvent` carrying a salted commitment. Renew and migrate must carry a validated private payload; revocation is the one thing read from public data ([`31-runtime-enforcement.md`](31-runtime-enforcement.md#revocation-enforced-from-the-public-feed)).

```text
LicensePayload { schema_version: 1, network_id,
  payload_type: "issue" | "renew" | "migrate" | "revoke",
  commitment_salt: [u8; 32], license_id: uuid, product_id,
  kind: "lifetime" | "subscription", node_pubkey: hex | null,
  issued_at, effective_expiry: timestamp | null, terms_hash,
  replaces_commitment: hex | null, order_ref_hash: hex | null, reason_code: string | null }
license_commitment = sha256("DLABSOS-LICENSE-PAYLOAD-V1\0" || canonical(LicensePayload))

IssuerEvent { schema_version: 1, network_id, object_type: "license-event",
  event_id: uuid, issuer_pubkey, issuer_cert_id,
  sequence: u64,                // all issuer events, from 1
  prev_event_hash: hex | null,
  issue_counter: u64,           // cumulative; rises only on action=issue
  action: "issue" | "renew" | "migrate" | "revoke",
  license_commitment, replaces_commitment: hex | null, issued_at,
  authorization_refs: [hash] }  // cert + top-ups / capability grants used
event_hash = sha256(canonical(IssuerEvent))
signature  = ed25519_sign(domain || event_hash, issuer_secret)
```

- The random salt stops peers guessing a payload from candidate node/product. An out-of-scope event may replicate as validly signed bytes but **never yields a valid entitlement**.
- `event_id` = request/API idempotency; `event_hash` = integrity + storage address. The signature binds `license_commitment`, so the payload cannot be swapped.

## Sequence and counter rules

- First event: `sequence=1`, `prev_event_hash=null`; next: `sequence=prev+1`, `prev_event_hash=hash(prev)`.
- `issue`: `issue_counter=prev.issue_counter+1`; other actions keep it. It never drops, skips, or rises on non-`issue`.
- `issue_counter <= effective_quota` as proven by `authorization_refs`.

Quota checks need no full-history count, and a verifier can still rebuild from genesis.

## Rejected alternatives

- **One global hash chain with multiple writers** (`block:0, block:1, ...`) — it assumes each key is written once; with parallel issuers two offline resellers write different `block:42`, LWW keeps one so a valid block disappears from the materialized view, and no consensus picks a canonical block. Per-issuer chains avoid LWW/tombstone resolution.
