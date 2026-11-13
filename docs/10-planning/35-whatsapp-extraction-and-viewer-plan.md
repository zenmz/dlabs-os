# Rencana & Spesifikasi Teknis: Ekstraksi Cadangan WhatsApp di Server ke Database Khusus & Integrasi DAndroid

Dokumen ini memuat rencana kerja lengkap, spesifikasi kriptografi, skema database, dan panduan implementasi untuk memproses cadangan WhatsApp yang berada di server (`dlabs-sync-server`) dan menyajikannya secara interaktif di plugin web DLabs OS (`DAndroid`).

Dokumen ini disimpan sebagai acuan kerja untuk sesi berikutnya.

---

## 1. Ringkasan Status & Temuan Saat Ini

1. **Berkas Cadangan WhatsApp Sudah Ada di Server**:
   - Di server `72.62.122.22:8090`, berkas dari perangkat `android-b70e7205` telah tersinkronisasi di folder:
     `/data/storage/whatsapp/android-b70e7205/`
   - Berkas utama yang tersimpan:
     - `msgstore-2026-11-13.1.db.crypt14` (**145 MB**)
     - `msgstore-2026-11-10.1.db.crypt14` (**145 MB**)
     - `wa.db.crypt14`, `status_backup.db.crypt14`, `chatsettingsbackup.db.crypt14`, dan berkas inkremental harian.
     - Berkas kontak `android-b70e7205.json` (**29 KB**).
2. **Kunci Enkripsi 64-Digit Resmi Pengguna**:
   - Pengguna telah mengaktifkan *Cadangan Terenkripsi End-to-End* dan menyalin kuncinya:
     ```
     95b3e21d1b0ef538613644847e8f4e5b8d353c6bfb01d37ae1845cb244d459ea
     ```
   - Kunci ini **telah disimpan dengan aman di server** di:
     `/data/storage/whatsapp/android-b70e7205/e2ee_key.txt`
3. **Catatan Transisi Cadangan Baru**:
   - Berkas 145 MB yang saat ini tersimpan di server dibuat pada jam 11:04 WIB (sebelum kunci 64-digit diaktifkan pada jam 12:40 WIB).
   - Saat pengguna menekan tombol **"Cadangkan" (Back Up)** di WhatsApp HP, WhatsApp akan mengunci database terbaru menggunakan kunci 64-digit ini (`.crypt14` / `.crypt15`).
   - Aplikasi Android kita (`android-shell` v1.4.4) yang berjalan di latar belakang akan otomatis mendeteksi dan mengunggah berkas baru tersebut ke server.

---

## 2. Diagram Alur & Arsitektur Sistem

```mermaid
flowchart TD
    subgraph StorageServer ["Penyimpanan Berkas di Server (72.62.122.22)"]
        RawFiles["/data/storage/whatsapp/android-b70e7205/\n• msgstore-*.db.crypt14 / crypt15 (145MB)\n• Ekspor Chat .zip / .txt\n• e2ee_key.txt (64-digit key)"]
    end

    subgraph Decryptor ["Mesin Dekripsi & Parser WhatsApp"]
        KeyReader["Baca e2ee_key.txt (Root Key 32-byte)"]
        KDF["Derivasi Kunci via HMAC-SHA256\n(encryptionloop: b'backup encryption')"]
        AES["Dekripsi AES-256-GCM + Inflate zlib"]
        SQLiteMsgStore["Hasil Dekripsi: msgstore.db (SQLite)"]
        
        RawFiles --> KeyReader
        KeyReader --> KDF
        KDF --> AES
        RawFiles --> AES
        AES --> SQLiteMsgStore
    end

    subgraph Extractor ["Mesin Ekstraksi ke DB Khusus"]
        ExtractJob["Extractor Service (Go / Python)"]
        SQLiteMsgStore --> ExtractJob
        RawFiles -->|Ekspor .zip / .txt| ExtractJob
        
        ExtractedDB[(whatsapp_extracted.db\n/data/db/whatsapp_extracted.db)]
        MediaStore["/data/storage/whatsapp/extracted_media/<chat_id>/"]
        
        ExtractJob -->|Tabel wa_backups, wa_chats, wa_messages| ExtractedDB
        ExtractJob -->|Ekstraksi Foto & Voice Note| MediaStore
    end

    subgraph SyncAPI ["Endpoint REST API (dlabs-sync-server)"]
        API1["GET /api/v1/whatsapp/backups"]
        API2["POST /api/v1/whatsapp/extract"]
        API3["POST /api/v1/whatsapp/decrypt"]
        API4["GET /api/v1/whatsapp/chats"]
        API5["GET /api/v1/whatsapp/chats/{id}"]
        API6["GET /api/v1/whatsapp/media/{chat_id}/{file}"]
        
        ExtractedDB --> SyncAPI
        MediaStore --> SyncAPI
    end

    subgraph DAndroid ["Plugin DLabs OS (DAndroid)"]
        Service["DAndroidSyncService.php"]
        Controller["DAndroidController.php"]
        UI["WhatsAppViewer.svelte"]
        
        SyncAPI <-->|HTTP REST + Bearer Token| Service
        Service --> Controller
        Controller --> UI
    end
```

---

## 3. Spesifikasi Kriptografi Dekripsi WhatsApp

Untuk mendekripsi cadangan dengan kunci 64-digit hex:
- **Kunci Mentah (*Root Key*)**: `bytes.fromhex("95b3e21d1b0ef538613644847e8f4e5b8d353c6bfb01d37ae1845cb244d459ea")` (32 bytes).
- **Algoritma Derivasi Kunci (*Key Derivation*)**:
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
          bytestowrite = min(output_bytes, len(data))
          output += data[:bytestowrite]
          i += 1
      return output
  ```
- **Struktur Berkas `.crypt14` / `.crypt15`**:
  - `Header Protobuf`: Panjang ditentukan oleh varint pada 1–2 byte pertama (umumnya 158 atau 194 byte).
  - `IV (Initialization Vector)`: 16 byte diekstrak dari field protobuf `e2ee_key_data.encryption_iv`.
  - `Ciphertext`: Sisa isi berkas hingga 32 byte terakhir.
  - `Auth Tag`: 16 byte sebelum checksum (atau 16 byte terakhir pada multifile).
  - `Checksum`: 16 byte terakhir (MD5 dari ciphertext + auth tag).
- **Hasil Dekripsi**: Dekompresi zlib (`zlib.decompress`) menghasilkan database SQLite utuh `msgstore.db`.

---

## 4. Skema Database Ekstraksi (`whatsapp_extracted.db`)

Database SQLite khusus berlokasi di `/data/db/whatsapp_extracted.db`:

```sql
CREATE TABLE IF NOT EXISTS wa_backups (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    device_id TEXT NOT NULL,
    filename TEXT NOT NULL,
    file_path TEXT NOT NULL,
    file_size INTEGER NOT NULL,
    backup_type TEXT NOT NULL, -- 'crypt14', 'crypt15', 'zip_export', 'txt_export', 'sqlite'
    status TEXT NOT NULL DEFAULT 'uploaded', -- 'uploaded', 'encrypted', 'processing', 'extracted', 'failed'
    metadata_json TEXT,
    error_message TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    extracted_at DATETIME,
    UNIQUE(device_id, filename)
);

CREATE TABLE IF NOT EXISTS wa_chats (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    backup_id INTEGER,
    device_id TEXT NOT NULL,
    chat_jid TEXT NOT NULL,
    chat_title TEXT NOT NULL,
    is_group INTEGER DEFAULT 0,
    total_messages INTEGER DEFAULT 0,
    participants_json TEXT,
    last_message_text TEXT,
    last_message_sender TEXT,
    last_message_time DATETIME,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY(backup_id) REFERENCES wa_backups(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS wa_messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    chat_id INTEGER NOT NULL,
    backup_id INTEGER,
    device_id TEXT NOT NULL,
    sender TEXT NOT NULL,
    is_from_me INTEGER DEFAULT 0,
    is_system INTEGER DEFAULT 0,
    message_text TEXT,
    message_date TEXT,
    message_time TEXT,
    timestamp_ms INTEGER,
    has_attachment INTEGER DEFAULT 0,
    attachment_filename TEXT,
    attachment_type TEXT, -- 'image', 'video', 'audio', 'document'
    attachment_path TEXT,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY(chat_id) REFERENCES wa_chats(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_wa_chats_device ON wa_chats(device_id);
CREATE INDEX IF NOT EXISTS idx_wa_messages_chat ON wa_messages(chat_id);
CREATE INDEX IF NOT EXISTS idx_wa_messages_timestamp ON wa_messages(timestamp_ms);
```

---

## 5. Rencana API Server (`dlabs-sync-server`)

| Endpoint | Method | Deskripsi |
| :--- | :---: | :--- |
| `/api/v1/whatsapp/backups` | `GET` | Mengambil daftar seluruh berkas cadangan dan status ekstraksinya. |
| `/api/v1/whatsapp/decrypt` | `POST` | Meminta server mendekripsi berkas `.crypt14/15` menggunakan kunci yang tersimpan / diinput. |
| `/api/v1/whatsapp/extract` | `POST` | Memicu ekstraksi isi `msgstore.db` atau arsip `.zip` ke `whatsapp_extracted.db`. |
| `/api/v1/whatsapp/chats` | `GET` | Mengambil daftar percakapan terekstrak (filter `device_id` & pencarian judul). |
| `/api/v1/whatsapp/chats/{id}` | `GET` | Mengambil isi pesan percakapan tertentu secara terpaginasi. |
| `/api/v1/whatsapp/media/{chat_id}/{filename}` | `GET` | Streaming berkas media (foto, voice note `.opus`, dokumen). |

---

## 6. Rencana Integrasi Plugin DAndroid

1. **`DAndroidSyncService.php`**:
   - Menambahkan method pemanggil API server di atas.
2. **`DAndroidController.php`**:
   - Meneruskan data dari sync server ke antarmuka web DLabs OS.
3. **`WhatsAppViewer.svelte`**:
   - Menambahkan tombol/panel **"Cadangan Cloud WhatsApp"** yang menampilkan status berkas di server.
   - Menyediakan form input kunci 64-digit atau tombol *“Dekripsi Otomatis menggunakan Kunci Terdaftar”*.
   - Menampilkan bubble obrolan interaktif lengkap dengan avatar, warna pengirim grup, pemutar audio pesan suara, dan pencarian percakapan.

---

## 7. Checklist Eksekusi Sesi Berikutnya

- [ ] Pastikan cadangan baru di HP sudah selesai dibuat via tombol **Cadangkan** di WhatsApp.
- [ ] Verifikasi kedatangan berkas baru di `/data/storage/whatsapp/android-b70e7205/`.
- [ ] Jalankan skrip dekripsi dan ekstraksi ke `/data/db/whatsapp_extracted.db`.
- [ ] Daftarkan endpoint API WhatsApp di `dlabs-sync-server` dan bangun ulang container docker.
- [ ] Perbarui `DAndroidSyncService.php`, `DAndroidController.php`, dan `WhatsAppViewer.svelte`.
- [ ] Uji coba buka dan baca percakapan di browser web DLabs OS.
