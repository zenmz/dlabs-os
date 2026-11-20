# Marketplace Vertical Threat Model

Goods vertical threats; read before changing listing, search, reputation, or PII. No escrow and permissionless listings mean most threats have only dampeners ([`02-ecosystem-concept.md`](02-ecosystem-concept.md)). License threats: `docs/00-reference/60-licensing/10-trust-chain.md`.

| Threat | Impact | v1 dampener | Residual risk |
|---|---|---|---|
| Listing flood (spam) | Search results dominated by the biggest publisher | Receiver-side control: store only answers to own queries + per-answer quota, trust-graph-weighted order, block per `endpoint_id` | A node following many sellers can still be flooded. |
| Reputation sybil | Fake score | Weight ~0 for witnesses outside the trust graph; `TradeReceipt` must bind to a real order | An attacker inside the victim's contact circle still has weight. |
| Review-ring collusion | Reputation built without real transactions | Two-signature receipt + `order_ref_hash` | A ring that really trades small amounts is indistinguishable. |
| Extortion via bad-review threats | Seller pressured | Unilateral receipts weigh ~0 | Social pressure stays effective in small circles. |
| Seller takes money, ships nothing | Direct buyer loss | Reputation + paid badge raise the cost of fraud | **No escrow** — whoever pays first bears it fully. |
| Buyer address leaked/abused | Physical danger, not just data | PII only via encrypted mailbox, never in feeds; limited retention; no "share order details" button | A legitimate recipient can copy and spread it outside the system. |
| Badge mistaken for guarantee | Careless buyer | Normative UI language + one-tap explanation ([`05-cross-vertical-invariants.md`](05-cross-vertical-invariants.md)) | User perception cannot be forced by documents. |
| Listing offers illegal goods | Legal trouble for seller, network reputation | No central filter; local per-node block | The system deliberately does not filter; responsibility is the seller's. |
| Listing photo forged/stolen | Misleads buyer | Media hash binds bytes to the listing (anti-swap), not anti-plagiarism | Genuine bytes of someone else can still be attached. |

## Not security targets

Preventing seller cheating (reputation cost only), verifying goods exist/are legal/match, filtering listings by content.
