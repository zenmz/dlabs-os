# Publisher → Signer Review

How a third-party package reaches the catalog: a publisher node submits, a DLabs signer node reviews and publishes with real signatures. Read before touching `Submission/` (DMarket) or `Submission/`, `Listeners/`, `Jobs/` in `DMarketOps`.

**Port status (Rust):** the publisher half is `src/submission.rs` + `GET/POST /submissions`; the signer half (intake, review endorsement) is `DMarketOps` (W3, P2.2).

## Flow

```mermaid
sequenceDiagram
    participant P as Publisher (DMarket)
    participant S as Signer (DMarketOps)
    participant B as Buyers
    P->>P: store zip, OutboundSubmission (delivery=local|sent|failed)
    P->>S: blobPin(zip) + mailbox dmarket-ops/app-submission {fields, artifact_sha256}
    S->>S: AppSubmissionMailboxListener → SubmissionIntake::recordRemote (sender-scoped)
    S->>P: PullSubmissionArtifactJob: blobPull(sender, sha256), re-hash, attach
    S->>S: reviewer approves with ops + release cert passphrases
    S->>B: CatalogPublishService (product + offers) + ReleasePublishService (release) on CatalogTopic
    S->>P: mailbox dmarket-submissions/app-submission-status {status, reviewer_note}
```

- The zip never travels inline: the mailbox caps payloads at 400 KB. The publisher pins it; the signer pulls it and attaches it only if its sha256 equals the declared `artifact_sha256`.
- The publisher identity is the daemon-verified mailbox `sender`, never a payload field. `dmarket_app_submissions` is unique on `(publisher_endpoint_id, submission_id)`, so one publisher cannot pre-empt another's id; replays are no-ops.
- A submission without a target signer (or targeted at this node) skips the mailbox: `LocalSubmissionCreated` is picked up by DMarketOps on the same node.
- Approve (`SubmissionPublisher`) reviews the source, **encodes PHP** (for DLabs-tier releases), and signs `ProductDefinition` (ops cert, `catalog_version` = highest valid + 1, storefront `assets` extracted from the zip) + `PackageRelease` (release cert) + review endorsement bound to the publisher's `store_pubkey`.
- **Store owns pricing and payments:** The submitting developer's Store publishes and signs its own `VendorOffer`s (price, `billing_period_days`, and `payment_channels`) using its own `store` key. Updating price, subscription period, or payment channels does **not** require DLabs re-review; re-review is only required when package code/artifacts change.
- Ownership is per `store_pubkey` (and `endpoint_id` from `StoreProfile`). Slugs are compared folded (case, `-`, `_`, like `PluginPackager` folder names) against packages installed on the signer node; protected slugs are always refused, and `PluginPackager` itself refuses to overwrite a folder holding a different or protected package.
- A claim stuck in `publishing` (worker killed mid-publish) can be taken over after 15 minutes.
- The status reply is accepted only from the signer the submission was sent to (`SubmissionStatusListener`).
- Decided submissions (`published`, `rejected`) answer 409 to a second review.

## Limits

- DLabs focuses on package control (code review + PHP encoding + release signature), never holding or settling the store's money.
- Community stores can sell without a DLabs review ([`47-store-identity-trust-tiers-and-submission.md`](47-store-identity-trust-tiers-and-submission.md)).
