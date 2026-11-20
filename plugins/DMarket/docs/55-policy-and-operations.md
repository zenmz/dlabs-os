# Product Policy, Terms, Privacy, and Business Operations

Policy for terms, privacy, accounting, incidents, and seller position. Read before drafting terms or any pre-sale gate. Not legal advice; Terms/EULA/reseller agreement MUST be professionally reviewed before real sales.

## Cryptographic entitlement is not the whole legal contract

`LicensePayload` proves a device may open a product. It does not transfer copyright, guarantee refund/warranty/support, replace invoices/tax/bookkeeping, settle payment disputes, or set jurisdiction. Those live in versioned terms outside the ledger; their hash binds to ProductDefinition, order, and private LicensePayload.

## Versioned terms

```text
TermsDocument {
  terms_version,
  product_scope,
  locale,
  content_sha256,
  effective_from,
  publisher_cert_id,
  signature,
}
```

- ProductDefinition points to `terms_version` + `terms_hash`; buyer signs `accepted_terms_hash` in OrderRequest; LicensePayload stores it.
- Changes are never silently retroactive; renewal asks acceptance when the hash changes.
- Old lifetime licenses keep purchase-time terms unless legal clauses define an update mechanism (needs review).

## Reseller agreement

`ResellerCert.reseller_agreement_hash` commits (without publishing) to an agreement covering: product/kind/term/quota/minimum price; no key sharing; payment verification and record retention; refund/chargeback responsibility; no package modification; incident reporting deadline; termination and cascade; support/migration.

## Default buyer policy (v1)

| Area | Default |
|---|---|
| Core license | Lifetime, one active device binding. |
| Plugin/widget | Lifetime or subscription per offer. |
| Device migration | Manual verification; 24-hour cooldown; abuse escalation. |
| Refund | Manual per seller terms; successful refund followed by revoke. |
| Chargeback/fraud | Seller reports to admin; entitlement may be revoked per evidence/policy. |
| Product retired | No new sales; existing lifetime still verifies; package mirror/support per published sunset policy. |
| Subscription lapse | Data not deleted; features gated until renewal. |

## Privacy and retention

| Store | Holds | Never holds |
|---|---|---|
| Global/public store | seller endpoint/cert/offer; public event commitments, counters, timestamps | buyer identity, node key, product purchase, bank data, transfer proof |
| Buyer local vault | LicenseBundle/private payload; order messages; optional payment proof; encrypted backup | |
| Seller local order DB | payment reference/proof/notes; buyer endpoint and order history; approval/license mapping; retention per terms/legal review | |

Prototype default: payment proof is marked for purge 180 days after order completion unless the operator sets a hold (a policy parameter, not a legal claim).

## Accounting and invoices

Payment stays out-of-band. v1 may store amount/currency/transfer reference locally and exports order/payment CSV; it issues no tax invoices, computes no tax/rate/withholding, and is not the accounting source of truth. Before launch the owner MUST define the invoice/receipt/tax workflow with professionals.

## Incident ownership

| Incident | Primary owner | Technical action |
|---|---|---|
| Buyer loses device | Originating seller; admin fallback | Verify → migrate/replacement. |
| Reseller key compromise | Reseller reports, admin/root decides | Freeze, revoke cert, inspect fork, cascade scope. |
| Operational signer compromise | Root council | Revoke cert, rotate key, audit issuance/revoke. |
| Package malware/release compromise | Release owner + root council | PackageWithdrawal, rotate release signer, incident notice. |
| Payment dispute | Seller/business admin | Preserve local evidence, refund/revoke per terms. |
| Root share loss | Root council | Recovery drill/rotation; do not improvise the threshold. |

## Marketplace vertical: DLabs position and seller responsibility

Unlike the license vertical (DLabs sells), DLabs is a software provider, not marketplace operator: no listings, funds, shipping, dispute mediation, or commission ([`02-ecosystem-concept.md`](02-ecosystem-concept.md)).

**Seller responsibilities** (MUST be in terms before release):

- accuracy, availability, and legality of goods; fulfillment, shipping, returns;
- applicable tax and business-licensing obligations (the software MUST NOT be positioned as a way to avoid reporting);
- buyer personal data received (address, phone): the seller is data controller for their own orders.

**Verified badge policy** (prerequisite before the first badge is sold, see [`52-marketplace/20-verified-badge.md`](52-marketplace/20-verified-badge.md)):

- written identity-check process with check level per tier;
- identity documents stored outside the P2P network with retention & purge; only the cert spreads;
- revocation policy: causes, who decides, and commitment to revoke on proven fraud (else the badge sells only an impression);
- fee refund policy on revocation;
- marketing language promising no goods guarantee.

**Order PII retention:** stored locally while the order runs + a dispute window, then offered for deletion; never kept forever.

## Gate before real sales

- final Terms/EULA and privacy notice professionally reviewed;
- final reseller agreement + incident contacts;
- refund/migration/support policy published;
- accounting/invoice/tax workflow defined;
- retention/purge/export tested;
- buyer can view and export accepted terms + LicenseBundle;
- admin can prove the offer/order/approval hash chain without exposing data to the mesh.
