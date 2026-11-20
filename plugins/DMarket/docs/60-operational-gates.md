# Operational Gates — DMarket & Licensing

Only pass/fail gates (G1–G9) to prove before each rollout stage. Decisions, defaults, and residual risks: [`docs/00-reference/60-licensing/`](../../../docs/00-reference/60-licensing/README.md).

## G1 — Canonical crypto specification

- Canonical bytes/test vectors across Rust/PHP/JS for every signed object.
- Domain separation, network id, schema rejection, root threshold verification.
- Root rotation old+new dual-threshold.
- SignerEndpointBinding fails if either signature/key is swapped.
- Mutation test: one bit changed → verify fails.

## G2 — Ledger/fork/CRDT chaos

- Two resellers append in parallel without conflict key.
- Snapshot merge in random order yields the same event set.
- Invalid put/delete never enters the authoritative store; no wire delete exists.
- Missing parent/ref → quarantine, then automatically valid once data arrives.
- Same issuer+sequence, two hashes → fork detected, no LWW winner.
- Same `authority_id`+`authority_sequence`, two hashes → **governance fork** detected (not only issuer fork); branch quarantined, no auto-pick.
- Authority genesis: event with `authority_sequence=1/prev=null`; an event from a cert not yet arrived is quarantined, then valid after `cert-issue` arrives.
- Two active `root:epoch` without a linking `root-rotate` are rejected.
- Local store rollback triggers a high-water alarm; rebuilding from genesis equals the materialized cache.

## G3 — Quota and delegation

- Issue at exactly the quota is accepted; quota+1 rejected.
- Top-up is idempotent; a duplicate ref is not counted twice.
- Renew/migrate do not increase `issue_counter`.
- Product/kind/term outside the cert is rejected.
- Revoke `none`, `from_issue_counter`, `all` follow scope.
- Action without a capability in the cert is rejected (e.g. reseller using `license.revoke.any`).
- Cascade `all` without threshold root signatures is rejected even if the cert has `reseller.revoke.cascade`; `reseller.issue` by operational without grant is rejected.
- A backdated event after the revoke cutoff does not pass merely because of an old timestamp.

## G4 — License lifecycle

- Issue lifetime/subscription, renew before/after expiry, migrate, revoke.
- Crash before/after sign/publish/delivery still yields one license issue.
- A competing successor triggers quarantine; privileged revoke wins.
- Device pubkey mismatch rejects the entitlement.
- LicenseBundle suffices for offline import without the vendor online.

## G5 — Key operation

- Plaintext key file never appears.
- Argon2id wrong passphrase/machine-id/AAD fails.
- Passphrase rewrap preserves the pubkey.
- Operational device loss → key/cert rotation drill.
- Root 2-of-3 ceremony + backup/restore per share.
- Browser cannot call the privileged signer endpoint directly via CORS.
- Memory/log audit does not leak passphrase/private key.

## G6 — Mailbox/order

- Direct, recipient offline→relay→delivery, duplicate delivery, receipt retry.
- DMarket envelope does not appear in DChat history.
- Invalid/replayed order state transitions are rejected.
- Payment proof does not enter global docs/ledger.
- Approve is idempotent and yields one event/license.

## G7 — Runtime enforcement

- Plugin/widget loader gate + backend middleware are consistent.
- Daemon down/unknown → premium fails closed; DMarket/recovery stays openable.
- Trial is not an error fallback.
- Clock rollback/expired/revoked/stale UX is clear.
- An attacker changing a frontend flag does not open a backend capability.

## G7b — Package supply chain

- Modified ZIP/manifest/hash/signature/platform/compat mismatch is rejected.
- A reseller key cannot create a valid PackageRelease.
- P2P/HTTPS/manual mirror produce identical decisions for the same bytes.
- Interrupted install rolls back; duplicate blob/license delivery is idempotent.
- Protected DMarket stays openable in core restricted mode.

**PASSED** via a real `plugin:dhalo` purchase across two `p2pd` (order → license → bytes → installed → `LicenseGate` open) plus counter-tests (tampered bytes rejected, DMarket refuses uninstall). Findings: `docs/00-reference/60-licensing/20-license-chain.md` ("Full chain proven + two findings"). Still open, MUST be fixed before G8: revocation did not close the gate unless the seller resent the bundle.

## G8 — Closed pilot

- One admin, at least two resellers, several buyers across macOS/Windows/Linux.
- Simulate 7 days offline, catch-up, revoke, key-copy fork, reinstall migration.
- Root/admin/reseller key-loss tabletop.
- No critical/high security finding before real sales.

## G9 — Commercial readiness

- Terms/EULA/privacy/reseller agreement professionally reviewed.
- Final operational refund/migration/support/accounting/retention policy.
- Buyer exports accepted terms + license backup; seller exports accounting record.
- Payment proof purge/legal hold and incident contact drill pass.
