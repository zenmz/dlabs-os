# Reseller delegation: scope, quota, top-up, cascade revoke

`ResellerCert`, quota semantics/enforcement, top-up, parallel-key detection, revoke. Code: `Cert/ResellerCert`, `Governance/QuotaTopup`, `Governance/CascadeRevoke`, `Verifier/QuotaVerifier`. Capabilities: [`10-trust-chain.md`](10-trust-chain.md#capability-vocabulary).

## `ResellerCert`

```text
ResellerCert { schema_version, network_id, cert_id, reseller_pubkey,
  display_name_hash | null,
  product_scope: ["dlabsos-core", "plugin:*", "widget:{slug}", ...],
  allowed_kinds: ["lifetime", "subscription"],
  max_subscription_days: u32 | null, base_quota: u64,
  reseller_agreement_hash, not_before, not_after, root_epoch,
  root_signatures: [Signature; threshold] }
```

`display_name_hash` only links to a local/catalog profile; real names need not be broadcast. Validity limits: [`README.md`](README.md#default-parameters-v1).

## Quota

Quota = number of **new entitlements** the cert may issue, bound to `cert_id` (a new cert starts a fresh counter).

| Action | Consumes quota |
|---|---|
| `issue` | 1 |
| `renew` of the same subscription | 0 |
| `migrate` | 0 |
| `revoke` | 0, and **never returns quota** |
| Unpaid license never issued | 0 |

The quota is locked by the base cert and signed top-ups with a one-way structural counter; revoke never returns quota, which rejects reissuing without authorization (issue -> revoke -> issue cycling).

```text
effective_quota = ResellerCert.base_quota + sum(unique valid topups referenced)
issue_counter == previous_issue_counter + 1
issue_counter <= effective_quota
```

The PHP `QuotaVerifier` enforces this before an event is valid; the UI cannot bypass it.

## Top-up (`QuotaTopup`)

```text
QuotaTopup { topup_id, reseller_cert_id, additional_quota, issued_at,
  reason_code: "prepaid-credit" | "correction" | "promotion",
  authority_id, authority_sequence, prev_authority_hash }
```

- Only the root council or an operational signer with `reseller.topup`; a reseller cannot top up itself.
- Immutable, idempotent by `topup_id` + hash.
- Cancelling a wrong top-up needs a negative `quota-adjustment` **only if unspent**; if spent, revoke licenses/cert. Never silently invalidate a counter retroactively.

## Scope and term

The verifier matches `product_id` against `product_scope`, `kind` against `allowed_kinds`, for subscriptions `effective_expiry - issued_at <= max_subscription_days`, and the event inside cert validity. Renew cannot dodge `max_subscription_days`: each renew is capped per term and by the 400-day horizon ([`23-license-lifecycle.md`](23-license-lifecycle.md#renew-subscription)).

## Parallel key use

Two machines sharing one key produce e.g. `sequence=18, issue_counter=11` with different licenses X/Y: two stored events with different hashes = fork evidence; the issuer is suspended until the incident is handled. **One issuer private key is active on one device only**; replacement means cert/key rotation, never copying the key.

## Revoking a reseller

Default **non-cascade**: revoking a `ResellerCert` stops new events; licenses validly issued before the cutoff stay active (buyers are not punished for the reseller's later problems). Root/admin may issue:

```text
CascadeRevoke { reseller_cert_id, mode: "none" | "from_issue_counter" | "all",
  from_issue_counter: u64 | null, product_scope: [string] | null,
  effective_at, reason_code }
```

| Mode | Effect |
|---|---|
| `none` | Only the cert is revoked; descendants stay valid. |
| `from_issue_counter:N` | Revokes issues with counter `>= N` (fork/compromise from a known point). |
| `all` | Revokes all descendants (mass fraud / compromise since start). Root council only. |

`product_scope` narrows the cascade. A cascade needs root threshold signatures or an operational signer with explicit `reseller.revoke.cascade`; default operational certs never get mode `all`. A dual claim on one license is resolved by a governance-admin revoke, not automatic selection ([`23-license-lifecycle.md`](23-license-lifecycle.md#effective-entitlement-fold-licensefold)).

## Required monitoring

Quota usage at 70/90/100%, sequence gaps/stale head, fork evidence, issue velocity, cert expiry, large top-ups.

## Rejected alternatives

- **Returning quota when a license is revoked** — it would permit reissuing licenses without authorization.
