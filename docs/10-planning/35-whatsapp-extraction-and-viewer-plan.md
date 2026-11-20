# WhatsApp backup extraction and DAndroid viewer plan

Plan for decrypting WhatsApp backups held on the sync server (`dlabs-sync-server`), extracting them into a dedicated database, and showing them in the DAndroid plugin. Read before working on the WhatsApp pipeline; nothing here is implemented yet.

## 1. Current state

- Server `72.62.122.22:8090` holds device `android-b70e7205` files under `/data/storage/whatsapp/android-b70e7205/`: `msgstore-2026-11-13.1.db.crypt14` and `msgstore-2026-11-10.1.db.crypt14` (145 MB each), `wa.db.crypt14`, `status_backup.db.crypt14`, `chatsettingsbackup.db.crypt14`, daily incrementals, contacts `android-b70e7205.json` (29 KB).
- End-to-end encrypted backup is enabled; the 64-hex-digit key is stored on the server at `/data/storage/whatsapp/android-b70e7205/e2ee_key.txt` (never put the key in docs).
- The 145 MB files predate the key (made 11:04 WIB, key enabled 12:40 WIB). A new "Back Up" in WhatsApp encrypts with the key (`.crypt14`/`.crypt15`); `android-shell` v1.4.4 detects and uploads it automatically.

## 2. Pipeline

```
raw files (crypt14/15, zip/txt exports, e2ee_key.txt)
  -> decryptor: root key -> HMAC-SHA256 key derivation -> AES-256-GCM -> zlib inflate -> msgstore.db
  -> extractor (Go/Python) -> /data/db/whatsapp_extracted.db + /data/storage/whatsapp/extracted_media/<chat_id>/
  -> REST API (dlabs-sync-server, Bearer token)
  -> DAndroid: DAndroidSyncService.php -> DAndroidController.php -> WhatsAppViewer.svelte
```

## 3. Decryption spec

- Root key: 32 bytes from the hex key.
- Key derivation:
```python
def encryptionloop(first_iteration_data: bytes, privateseed: bytes = b"\x00" * 32, message: bytes = b"backup encryption", output_bytes: int = 32):
    privatekey = hmac.new(privateseed, msg=first_iteration_data, digestmod=sha256).digest()
    data = b""
    output = b""
    permutations = math.ceil(output_bytes / 32)
    i = 1
    while i < permutations + 1:
        hasher = hmac.new(privatekey, msg=data, digestmod=sha256)
        if message is not None:
            hasher.update(message)
        hasher.update(i.to_bytes(1, byteorder="big"))
        data = hasher.digest()
        output += data[:min(output_bytes, len(data))]
        i += 1
    return output
```
- `.crypt14`/`.crypt15` layout: protobuf header (length from varint in the first 1-2 bytes, usually 158 or 194 bytes); IV = 16 bytes from protobuf field `e2ee_key_data.encryption_iv`; ciphertext = rest up to the last 32 bytes; auth tag = 16 bytes before the checksum (last 16 bytes on multifile); checksum = last 16 bytes (MD5 of ciphertext + auth tag).
- Output: `zlib.decompress` yields the SQLite `msgstore.db`.

## 4. Extraction schema

`/data/db/whatsapp_extracted.db` (SQLite): `wa_backups` (device_id, filename, file_path, file_size, backup_type crypt14|crypt15|zip_export|txt_export|sqlite, status uploaded|encrypted|processing|extracted|failed, metadata_json, error_message, extracted_at; UNIQUE(device_id, filename)); `wa_chats` (backup_id FK cascade, device_id, chat_jid, chat_title, is_group, total_messages, participants_json, last_message_*); `wa_messages` (chat_id FK cascade, backup_id, device_id, sender, is_from_me, is_system, message_text, message_date/time, timestamp_ms, has_attachment, attachment_filename/type image|video|audio|document/path). Indexes: `wa_chats(device_id)`, `wa_messages(chat_id)`, `wa_messages(timestamp_ms)`.

## 5. Server API (`dlabs-sync-server`)

| Endpoint | Method | Purpose |
|---|---|---|
| `/api/v1/whatsapp/backups` | GET | List backup files and extraction status. |
| `/api/v1/whatsapp/decrypt` | POST | Decrypt a `.crypt14/15` file with the stored or supplied key. |
| `/api/v1/whatsapp/extract` | POST | Extract `msgstore.db` or a `.zip` archive into `whatsapp_extracted.db`. |
| `/api/v1/whatsapp/chats` | GET | List extracted chats (filter `device_id`, title search). |
| `/api/v1/whatsapp/chats/{id}` | GET | Paginated messages of one chat. |
| `/api/v1/whatsapp/media/{chat_id}/{filename}` | GET | Stream media (photos, `.opus` voice notes, documents). |

## 6. DAndroid integration

- `DAndroidSyncService.php`: methods calling the endpoints above.
- `DAndroidController.php`: forwards sync-server data to the web UI.
- `WhatsAppViewer.svelte`: "WhatsApp cloud backup" panel with file status; 64-digit key form or "decrypt with registered key"; chat bubbles with avatars, group sender colors, voice-note player, chat search.

## 7. Next steps

- [ ] Confirm a new backup was made on the phone ("Back Up") and its files arrived in `/data/storage/whatsapp/android-b70e7205/`.
- [ ] Run decrypt + extract into `/data/db/whatsapp_extracted.db`.
- [ ] Register the API endpoints in `dlabs-sync-server` and rebuild the container.
- [ ] Update `DAndroidSyncService.php`, `DAndroidController.php`, `WhatsAppViewer.svelte`.
- [ ] Open and read a conversation in the DLabsOS web UI.
