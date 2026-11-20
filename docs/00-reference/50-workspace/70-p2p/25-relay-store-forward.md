# Relay Store-and-Forward & Mailbox Keys

Relay rules of the mailbox pipe (`mailbox.rs`). Pipe contract: [`40-mailbox.md`](40-mailbox.md).

- **Relay:** stores an encrypted blob addressed to the recipient's public key with a TTL (ALPN `dlabsos/p2p/mailbox-relay/0`; final recipient = `wire.recipient == self_id`). Retry stays the sender's job, and the relay never needs to be trusted to read content.
- **Ack is implicit:** via the recipient's direct receipt to the sender; the relay keeps no per-message receipt state. `delivered` is emitted only on the original sender node.
- **Outbox** (`MailboxOutboxStore`, `node.mailbox_outbox`): simple local file store, no CRDT sync. Written durably BEFORE any dial; after a failed direct dial (`DIRECT_DIAL_TIMEOUT` 4 s) the entry stays for periodic retry and is deposited with up to `MAX_PROXIES_PER_MESSAGE` = 3 swarm contacts.
- **Keys:** a separate X25519 pair per node, not derived from the Ed25519 identity key (no key reuse). `enc_pubkey` is bound to the identity by `enc_pubkey_sig` ([`20-contacts-directory.md`](20-contacts-directory.md)); `sender_enc_pubkey` is in the signed bytes of every envelope.

## Relay quota layers

| Layer | Rule |
|---|---|
| Known contact | A proxy accepts a deposit only from a contact it knows |
| Per sender-recipient pair | `MAX_PER_SENDER_RECIPIENT` = 50 |
| Disk with LRU | `MAX_TOTAL_DISK_BYTES` = 50 MiB, `evict_lru_until_under` |
| TTL | `MAX_TTL_SECS` = 7 days |

Receiver-side inbox quota (reject, never evict): [`40-mailbox.md`](40-mailbox.md).

## Rejected alternatives

- Converting the Ed25519 identity key into X25519 — key reuse for two purposes.
- CRDT sync of the outbox — would replicate temporary queue load to unrelated nodes.
