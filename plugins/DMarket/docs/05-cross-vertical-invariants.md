# Cross-Vertical Invariants

Invariants for both verticals; read before writing UI or wire objects that show trust, identity, or personal data. License-only: `docs/00-reference/60-licensing/40-invariants.md`.

- **Identity is not a guarantee.** A valid signature only proves who issued an object, not that its content is true. UI is FORBIDDEN to render "cryptographically verified" as "safe"/"trusted".
- **Badge is not a goods guarantee.** The verified badge states identity was checked; FORBIDDEN to show it as a guarantee of goods, shipping, or refund.
- **PII is FORBIDDEN in broadcast.** Name, address, phone, receipt number, and buyer identity travel only via the encrypted mailbox to the counterparty. Goods PII is sent only after `Accepted`, never into feeds.
- **Objects without authority MUST be shown as they are.** A self-signed listing is FORBIDDEN to carry a visual marker resembling a root-signed object.
- **Reputation is not authority.** Score is computed locally per node; there MUST NOT be a single global score treated as shared truth ([`38-reputation-and-trust-graph.md`](38-reputation-and-trust-graph.md)).
- **The system does not decide disputes.** No mechanism cancels a transaction, holds funds, or declares a party right authoritatively.
