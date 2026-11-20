# Trust chain: root council, certs, capabilities

`Root -> Operational / Reseller / Release` cert chain, `RootPolicy`, capabilities, verification. Keys: [`11-key-protection.md`](11-key-protection.md); threats: [`12-threat-model.md`](12-threat-model.md).

## Scope

The chain binds the license vertical and the verified-seller badge only. Marketplace listings rely on the seller's own P2P endpoint identity (no cert, no path to root); the chain must not be extended to gate who may sell.

## Key classes

| Key | Storage | Role |
|---|---|---|
| Root council (shares A/B/C) | Cold, offline, separate holder/device/location | 2-of-3. Genesis, issue/revoke signer certs, root rotation, `cascade-revoke` mode `all`. Never approves daily orders. |
| Operational admin signer | Warm, machine-bound | `OperationalSignerCert`; daily approve/renew/migrate/revoke, catalog, top-up. |
| Reseller signer | Warm, machine-bound | `ResellerCert` (scoped, quota). |
| Release signer | Separate build workstation, unlocked per release | `ReleaseSignerCert`; signs `PackageRelease`/`PackageWithdrawal` only. |

One warm root key is rejected as a design: a laptop loss, keylogger or ransomware could issue unlimited resellers or forge governance, so root keys are cold and operational keys are time-bound warm certs. A leaked signer key is fixed by revoking its cert without changing the trust anchor in any build.

The DMarket root is **not** the P2P membership `ca.key` (membership = transport trust; `RootPolicy` = who may issue entitlements/releases); reusing one key for both is forbidden. DMarket and DWallet keep **separate roots of trust** to limit compromise radius.

## `RootPolicy`

The build bakes a genesis `RootPolicy` (public keys + threshold), so root composition can change without reinstalling.

```text
RootPolicy { schema_version, network_id,   // "dlabsos-production-v1"
  epoch,                                   // starts 1, +1 per rotation
  root_keys: [{key_id, pubkey}], threshold: 2,
  valid_from, valid_until | null }
```

- Rejects `threshold < 1`; de-duplicates **per pubkey**, not per `key_id`.
- `RootRotation` references the old policy hash, carries the new policy (epoch+1), is signed by the old threshold **and** the new threshold, and spreads on the governance ledger. Dual signing stops someone holding only the old policy from moving root to their own keys.
- Buyer nodes need the genesis baked in: `license:root-policy:seed` ([`README.md`](README.md#known-limits-and-pitfalls)).

## Certs

```text
OperationalSignerCert { cert_id, holder_pubkey, capabilities: [...],
  product_scope: ["*"], quota: null /* unlimited, admin only */,
  not_before, not_after, root_epoch, root_signatures: [Signature; threshold] }

ReleaseSignerCert { cert_id, holder_pubkey, product_scope,
  capabilities: ["package.release"], not_before, not_after, root_epoch,
  root_signatures: [Signature; threshold] }
```

- A cert need not carry every capability. A capability absent from the cert is forbidden; the verifier rejects it.
- `ResellerCert` fields/quota: [`22-reseller-delegation.md`](22-reseller-delegation.md). It must be threshold-signed by root, or by an operational signer only if that cert has `reseller.issue` (not delegated by default); and have a stable `cert_id` so top-up/revoke is unambiguous.
- Release signer cannot issue/top-up/revoke; operational/reseller signers cannot sign releases, so a compromised sales laptop is not a supply-chain compromise. `CertResolver::resolve()` never returns `ReleaseSignerCert`; use `resolveReleaseSigner()`.

## Capability vocabulary

`App\Licensing\Capability` is a closed enum. The verifier rejects any action whose capability is not in the holder's cert; no other strings exist.

| Capability | Meaning | Default holder |
|---|---|---|
| `license.issue` | Issue a new entitlement (1 quota for a reseller). | operational, reseller |
| `license.renew` | Extend a subscription (no quota). | operational, reseller (own scope) |
| `license.migrate` | Move device binding (no quota). | operational, reseller (own licenses) |
| `license.revoke` | Revoke a license the holder issued. | operational, reseller |
| `license.revoke.any` | Revoke any issuer's license. | operational admin only |
| `catalog.publish` | Publish ProductDefinition, TermsDocument, BootstrapDirectory, admin VendorOffer. | operational admin |
| `reseller.issue` | Issue a `ResellerCert`. | root council; not delegated by default |
| `reseller.topup` | Issue `QuotaTopup`. | root council; operational if granted |
| `reseller.revoke` | Revoke a `ResellerCert` (cert-only, non-cascade). | root council, operational |
| `reseller.revoke.cascade` | `CascadeRevoke` modes `from_issue_counter`/product-scoped. | root council; operational if explicitly granted |
| `package.release` | Sign `PackageRelease`/`PackageWithdrawal`. | release signer only |

`cascade-revoke` mode `all` has **no capability**: valid only with threshold root signatures, so it stays a root decision.

## `SignerEndpointBinding`

The signing key is deliberately separate from the iroh transport identity and the X25519 key, so P2P compromise gives no license-issuing power. A buyer must not dial `reseller_pubkey`; the seller publishes:

```text
SignerEndpointBinding { binding_id, signer_cert_id, signer_pubkey,
  endpoint_id /* dialable iroh identity */, encryption_pubkey /* X25519 mailbox */,
  binding_sequence, not_before, not_after,
  signature_by_signer_key,
  signature_by_endpoint_key /* optional, NOT verified */ }
```

- Only `signature_by_signer_key` is verified (`isFullyValid()`). iroh's private key lives only in the Rust daemon, so a second signature would mean touching the domain-blind kernel or an arbitrary-sign API.
- `signature_by_endpoint_key` stays in the schema (`null` default) for wire compatibility and never affects verification.
- `endpoint_id` ownership is proven operationally: an order to a fake endpoint fails to dial (same precedent as `BuyerReplyAddress`).
- Offers/orders reference `binding_id`/hash. Endpoint rotation = new binding; no cert reissue while the signer key is unchanged.

## Reverse-chain verification (`ChainVerifier`)

1. Canonicalize, verify the event signature against `issuer_pubkey`.
2. Resolve `issuer_cert_id`.
3. Verify the cert's threshold root signatures against the `RootPolicy` epoch.
4. Cert valid at `event.issued_at`, capability matches action, scope, max term, cert not revoked.
5. Event extends a continuous, non-forked issuer chain.
6. Quota/lifecycle rules ([`22-reseller-delegation.md`](22-reseller-delegation.md), [`23-license-lifecycle.md`](23-license-lifecycle.md)).
7. Materialize the entitlement.

`issued_at` is not trusted alone: chain continuity + sequence prevent backdating without a fork. Subscription expiry uses local time ([`31-runtime-enforcement.md`](31-runtime-enforcement.md#clock-handling)).

## Domain separation (`DomainSeparation`)

Every signature covers `"DLABSOS-DMARKET-V1\0" || object_type || "\0" || canonical_payload`, so a cert signature cannot replay as an event, a catalog signature cannot replay as a license issue, and `network_id`/root epoch stop cross-network replay.

## Local signing boundary

No arbitrary-signing endpoint exists, and the browser never signs, so a compromised tab cannot sign arbitrary data. Crypto runs in an authenticated local service ([`11-key-protection.md`](11-key-protection.md#local-signing-boundary)).
