# DChat 1:1 messages never sent on Windows (2026-11-19)

Plan for a P2P daemon bug: the mailbox outbox writes `{msg_id}.json`, and DChat ids contain `:`, which Windows forbids in file names. Read when touching `MailboxOutboxStore` in `daemons/p2p/src/mailbox.rs`.

## Symptom

A DChat message to a connected peer stays with the clock icon and never arrives. P2P daemon log (2026-11-19 09:29:51 and 09:39:16), on every send:
`mailbox: gagal siapkan titipan app=dchat id=0982709420...:1795055955812 error=gagal simpan outbox lokal: tulis mailbox envelope`.
At the same time contact-sync to the peer succeeded, so the connection is fine; only the message path fails.

## Cause

- `mailbox.rs:902` `mailbox_send()` (`POST /mailbox/send`, called by DChat) calls `siapkan_titipan()` (`:918`, `:857-859`), which stores the entry via `MailboxOutboxStore::insert()`. Rule "persist to disk first, then send" dates from the first commit (`b6ac1a2`, 2026-09-11; comment at `:838-849`).
- `path_for()` (`:248-253`) builds `{msg_id}.json`. DChat ids look like `{endpoint}:{time}`; Windows rejects `:`, so `insert()` (`:257`) always fails on Windows.
- On failure `:926-927` logs a warning and returns `ok: true, persisted: false` WITHOUT sending, so DChat never learns it failed.
- `remove()` (`:261-265`) uses the same `path_for()`; `all()`, `sweep_expired()`, `evict_lru_until_under()` (`:267-330`) read every `.json` and take `msg_id` from the content, not the file name.
- Safe comparisons: inbox (`:400-413`) names files from the sender prefix plus SHA-256 of `(app, id)`; `custody.rs:385-393` and `blob_store.rs:183-186` accept only hex ids.

## Scope

Only the outbox; touches `daemons/p2p/src/mailbox.rs` and its in-file tests. No DB, no contract change (`POST /mailbox/send` and file contents unchanged); file names in `storage/daemons/p2p/mailbox/` change (empty on Windows since nothing was ever written; macOS may hold old `{msg_id}.json` entries).

## Plan

1. Outbox `path_for()` derives the file name from the hex SHA-256 of `msg_id`, as the inbox does: safe on every OS and closes the `\` gap (the old check rejected only `/` and `..`).
2. `remove()` also deletes the legacy `{msg_id}.json` when present and safe; otherwise old macOS entries are never removed after delivery and are resent until they expire.
3. Rust tests: `insert()` then `all()` and `remove()` for an id containing `:`, plus a control that a legacy-named entry is still read and removed by `remove()`.
4. `cargo test` in `daemons/p2p`, rebuild `p2pd.exe`, restart the `p2p` unit via the runner.
5. On screen: send a DChat message; the clock icon must become a check and the log must no longer print `gagal simpan outbox lokal`.

## Open points

The two failed messages are stored nowhere and must be resent after the fix.

## Not in scope

- Returning `ok: true` when persistence fails (`mailbox.rs:921-927`); the comment there marks it as an open decision in `plugins/DChat/docs/`.
- The transient DNS outage that kept P2P from finding peers (09:20-09:31).
