# Seller Verified Badge (Paid)

Paid `SellerBadgeCert`: mechanism, assertions, display rules. Read before building badge UI or issuance. Sold through the running order and cert path (`docs/00-reference/60-licensing/README.md`).

## 1. Why

The marketplace is permissionless ([`00-listing-and-seller.md`](00-listing-and-seller.md)) and reputation is slow (cold start, [`../38-reputation-and-trust-graph.md`](../38-reputation-and-trust-graph.md)). The badge is a signal that costs money, not compute, and DLabs's second revenue source ([`../02-ecosystem-concept.md`](../02-ecosystem-concept.md) §3).

## 2. Mechanism: zero new mechanism

A **time-limited cert** signed by DLabs, issued through the same ceremony as other certs:

```text
SellerBadgeCert {
  schema_version,
  network_id,
  object_type: "seller-badge",
  cert_id,
  holder_endpoint_id,        // seller endpoint — not a new pubkey
  tier,                      // v1: single tier
  not_before, not_after,     // time limit REQUIRED
  root_epoch,
  root_signatures,           // threshold, like other certs
}
```

Purchase flow **reuses the license vertical as-is**:

1. Seller orders product `dmarket-verified-seller` via the existing order protocol ([`../35-order-protocol.md`](../35-order-protocol.md)).
2. Manual payment + manual approve, like a license purchase.
3. DLabs runs the identity check outside the system (§3), then issues the cert via `CertIssuanceCeremony` (also used for operational/reseller/release certs).
4. The cert spreads via the existing governance feed; other nodes verify with `CertResolver` + `ChainVerifier` — **no new verification code**, only a new recognized cert type.

Renewal = new cert. Revocation = revocation event via the existing path; nodes that received it MUST stop showing the badge.

## 3. What the badge ASSERTS — and does NOT

**Asserts:** DLabs once checked the identity of this endpoint's holder to the level stated by its tier, at issuance time, and the cert is not expired/revoked.

**Does NOT assert:**

- that goods exist, are genuine, legal, or will ship;
- that the seller is or stays honest;
- refunds, guarantees, or mediation;
- that DLabs recommends the seller.

Display rules the implementation MUST enforce:

- Badge label says **verified identity**, never "trusted", "safe", "official", or "guaranteed".
- "What does this mean" MUST open in one tap from the badge and list the "does NOT assert" items above.
- The badge MUST NOT silently raise the reputation score. It is a separate signal shown alongside, not blended into the number.
- Visual cues for self-signed sellers MUST NOT resemble the badge.

## 4. Accepted consequences

- DLabs becomes identity checker: check process, document storage, and revocation policy must exist before the first badge is sold ([`../55-policy-and-operations.md`](../55-policy-and-operations.md)).
- Identity data MUST NOT enter the P2P network; only the cert spreads.
- A paid badge can read as "buying trust"; mitigate with fair price, short validity, real revocation on proven fraud, plain UI language.

## 5. Open questions

- v1 check level (contact & identity vs business documents); price and validity period.
- How UI shows listings published while badged after revocation (append-only objects keep traces).
