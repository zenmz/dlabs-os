# Licensing threat model

Threat matrix, fail-closed/open table, non-goals. Read when changing verification, key storage or freshness rules.

## Threat matrix

| Threat | Impact | v1 mitigation | Residual risk |
|---|---|---|---|
| Reseller key file stolen | Forged licenses | Argon2id + machine-id AEAD wrap, quota, sequence/fork detection, cert revoke | Full machine compromise reads machine-id and passphrase. |
| Admin laptop owned | Mass issue/revoke | Admin key is not root; root revokes the cert; volume monitoring | Damage before revoke spreads. |
| One root share lost | Governance disturbed | 2-of-3, backup + restore drill | Losing 2 = out-of-protocol recovery / new build. |
| Two root shares collude | Governance takeover | Separate holders/devices/locations + ceremony log | Fatal; software cannot fix. |
| Parallel issue from a copied key | Double sequence / fork | Per-issuer chain; duplicate sequence = fork evidence, suspend cert | Until a node sees both branches each can look valid. |
| Reseller exceeds quota under partition | Oversell | Fail-closed without contiguous head/freshness; per-cert quota | Isolated offline verifier cannot see other branches. |
| CRDT overwrite of an event | History lost | Content-addressed immutable keys | Storage DoS. |
| Replay from another network | Fake entitlement | `network_id`, object type, root epoch, domain separation | None. |
| Buyer copies license to another device | Piracy | Binding to iroh node pubkey | Root attacker can patch verifier. |
| Signer pubkey mistaken for endpoint | Order to wrong party | `SignerEndpointBinding` (signer-key signature only); ownership proven operationally | Stale binding needs rotation; fake `endpoint_id` shows only on dial. |
| Malicious local plugin calls signer | Issue/revoke against intent | No arbitrary-sign API, non-CORS token via Laravel, domain validation, re-auth, trusted-only issuer workstation | Same-origin plugin + unlocked key remains a risk. |
| Buyer changes system clock | Subscription never expires | High-water mark + rollback warning; optional freshness | No trusted server time offline. |
| Buyer reinstalls | License "lost" | Manual migrate with old order/license proof | Needs an admin/reseller reachable. |
| Fake revoke spread by a peer | Features locked | Verify signature/capability; reject invalid | Invalid-event flood = DoS. |
| Rotation voids history | All licenses die | Certs checked against epoch at issue time | Epoch bugs; test vectors mandatory. |
| Order/payment proof leaks to mesh | Personal data leak | Orders direct/relay encrypted; ledger holds only an optional hash | Relay sees sender->recipient metadata. |
| Vendor claims order unpaid | Business dispute | Local log + order id + payment reference hash | Not an escrow. |
| Malicious plugin bypasses UI gating | Premium for free | Kernel verifier + `RequireLicense` | Source available + root attacker can patch. |
| Ledger rolled back to old snapshot | Revokes lost | Highest verified heads/checkpoints; rollback alarm; catch-up | Old offline backup looks valid until sync. |

## Fail-closed vs fail-open

| Operation | When state is stale/ambiguous | Reason |
|---|---|---|
| Open a previously verified lifetime feature | **Local grace** + stale indicator | Offline-first; revoke is eventual. |
| Open a subscription | Grace only while local expiry not passed | Avoid false lock when mesh is down. |
| Issue/renew/migrate/top-up/revoke | **Fail-closed** | Changes rights; needs continuous, non-forked head. |
| Import new cert/event | Quarantine, do not activate | May await parent/cert/checkpoint. |
| Unknown schema / root epoch | **Fail-closed** | Downgrade/confusion. |

## Not v1 security goals

Stopping the owner patching the binary/verifier; detecting debuggers, VMs, disk cloning or machine-id emulation; hiding that two nodes transacted; trusted UTC offline; chargeback/refund disputes; stopping use of a revoked license before the revoke event is seen.
