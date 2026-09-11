# Invariant Desain DMarket & Lisensi v1

> Bagian dari klaster [`README.md`](README.md). Kalau implementasi bertentangan
> dengan invariant ini, implementasi yang salah — bukan dokumen yang dilonggarkan
> diam-diam.
>
> §1–§9 mengikat **vertikal lisensi**; §10 (2026-08-06) berlaku **lintas
> vertikal** dan tak boleh dilanggar vertikal marketplace.

## 1. Trust dan signature

- Setiap signed object WAJIB memuat `schema_version`, `object_type`,
  `network_id`, `key_id`, dan domain-separation tag.
- Byte yang ditandatangani WAJIB memakai canonical serialization tunggal.
- Root governance WAJIB M-of-N; satu key root tunggal tidak cukup.
- Key root, operational signer, reseller, release signer, identity P2P, dan
  encryption key WAJIB terpisah.
- License yang issuer-nya bukan root WAJIB membawa cert chain lengkap sampai ke
  root set yang trusted.
- Cert expired/revoked DILARANG menerbitkan event baru, tetapi histori event yang
  terbit saat cert valid tidak otomatis hilang kecuali ada revoke-cascade eksplisit.

## 2. Device binding dan entitlement

- Satu entitlement aktif menunjuk tepat satu `node_pubkey`.
- `node_pubkey` adalah iroh identity node yang sudah ada, bukan hardware fingerprint.
- Core hanya `lifetime`; plugin/widget boleh `lifetime` atau `subscription`.
- Subscription aktif bila `effective_expiry > local wall clock` dan tidak revoked.
  Tidak ada *trusted time*: jam lokal dipagari high-water mark event signed
  terbaru + toleransi rollback; jam yang mundur melewati toleransi menghasilkan
  status `clock-suspicious` (bukan otomatis aktif). Detail di
  [`15-threat-model.md`](15-threat-model.md) dan [`50-runtime-enforcement.md`](50-license/50-runtime-enforcement.md).
- Migrasi device WAJIB menghasilkan event yang menonaktifkan binding lama secara
  atomik di state machine (meski propagasi event tetap eventual).

## 3. Ledger dan canonicality

- Raw CRDT/DocStore DILARANG menyimpan ledger/katalog authoritative karena
  unrestricted delete/persist-before-validation. Dedicated store WAJIB
  validate-before-persist dan append-only.
- Gossip/ALPN/catch-up hanya transport; arrival order DILARANG menentukan event
  mana yang sah.
- Setiap issuer punya chain sendiri: `(issuer_key_id, sequence, prev_hash)`.
- Event key di DocStore content-addressed (`event:{hash}`) dan immutable.
- Dua event berbeda dengan issuer+sequence sama = **fork evidence**, bukan dua
  event yang dipilih berdasarkan last-write-wins.
- Node stale WAJIB fail-closed untuk aksi privileged (issue/renew/migrate/top-up);
  pembacaan entitlement existing boleh memakai cache lokal dengan label freshness.
- Unknown schema/algorithm/network WAJIB ditolak, bukan diabaikan permisif.

## 4. Kuota reseller

- Kuota ditegakkan di domain verifier, bukan UI.
- `issue` lisensi baru mengonsumsi satu unit kuota.
- `renew` entitlement yang sama dan `migrate` device tidak mengonsumsi unit baru.
- Dua entitlement aktif untuk `license_id` yang sama DILARANG.
- Top-up hanya sah dari root governance atau operational signer yang cert-nya
  eksplisit memberi capability `reseller.topup`.
- Reseller DILARANG menambah kuotanya sendiri atau memperluas product scope.

## 5. Revoke dan histori

- Revoke adalah event baru; event lama tidak dihapus/ditimpa.
- Revoke reseller default non-cascade.
- Cascade hanya sah bila root governance/authorized operational signer
  menandatangani scope cascade eksplisit.
- Revoke license individual mengalahkan renew/migrate yang sequence-nya lebih
  lama; event sesudah revoke butuh `restore` privileged eksplisit (ditunda v1).

## 6. Order dan privasi

- Order dan delivery lisensi dikirim P2P langsung/relay terenkripsi; DILARANG
  dibroadcast ke topic ledger global.
- Ledger publik mesh DILARANG memuat nama, alamat, bukti transfer, machine-id,
  passphrase hint, `node_pubkey` buyer, `license_id`, atau produk yang dibeli.
- Public event hanya memuat salted commitment opaque; private `LicensePayload`
  dikirim ke buyer dalam `LicenseBundle`.
- Bukti pembayaran hanya log lokal operator; private `LicensePayload` cukup
  menyimpan `order_ref_hash` opsional.
- Harga/kurs/keterangan pembayaran bukan bagian dari entitlement kriptografis.

## 7. Key storage

- Private key issuer DILARANG plaintext di disk.
- Machine-id bukan secret; ia hanya faktor pembungkus lokal tambahan.
- KDF WAJIB memory-hard (`Argon2id`), salted, parameter disimpan di envelope,
  lalu AEAD dengan associated data yang mengikat key role/network.
- Backup/restore dan rotasi key WAJIB diuji sebelum issuer boleh menjual.
- Root share DILARANG berada di laptop operasional harian yang sama dengan
  operational signer.

## 8. Runtime enforcement

- Verifikasi authoritative berjalan di kernel/daemon lokal, bukan hanya kondisi UI.
- Plugin/widget premium DILARANG memutuskan entitlement hanya dari flag frontend.
- Status `unknown` atau verifier unavailable fail-closed untuk fitur premium,
  tetapi UI harus menjelaskan sebab dan jalur recovery.
- Trial adalah policy eksplisit, bukan fallback otomatis dari error verifikasi.

## 9. Package supply chain

- Reseller DILARANG menandatangani atau memodifikasi release package.
- Setiap artifact WAJIB cocok `PackageRelease` publisher-signed oleh release key
  terpisah yang cert-nya berantai ke RootPolicy.
- Install DILARANG berjalan sebelum hash, signature, product id, version, platform,
  dan compatibility lolos.
- Artifact transport/mirror tidak dipercaya; trust hanya dari signed metadata+hash.
- DMarket sendiri WAJIB protected, free, dan selalu tersedia untuk recovery.

## 10. Lintas vertikal (2026-08-06)

Berlaku untuk vertikal lisensi **dan** marketplace
([`02-ecosystem-concept.md`](02-ecosystem-concept.md)):

- **Identitas ≠ jaminan.** Signature valid hanya membuktikan siapa menerbitkan
  objek, bukan bahwa isinya benar. UI DILARANG menerjemahkan "terverifikasi
  kriptografis" jadi "aman"/"terpercaya".
- **Badge ≠ jaminan barang.** Verified badge penjual menyatakan identitas pernah
  diperiksa; DILARANG ditampilkan sebagai jaminan barang, pengiriman, atau uang
  kembali ([`52-marketplace/20-verified-badge.md`](52-marketplace/20-verified-badge.md)).
- **PII DILARANG masuk broadcast.** Nama, alamat, telepon, nomor resi, dan
  identitas pembeli hanya lewat mailbox terenkripsi ke lawan transaksi —
  perluasan langsung §6, dan taruhannya lebih tinggi di marketplace karena
  alamat fisik ikut beredar.
- **Objek tanpa otoritas WAJIB tampil apa adanya.** Listing self-signed
  DILARANG diberi penanda visual yang menyerupai objek root-signed.
- **Reputasi bukan otoritas.** Skor dihitung lokal per-node; DILARANG ada satu
  skor global yang diperlakukan sebagai kebenaran bersama
  ([`38-reputation-and-trust-graph.md`](38-reputation-and-trust-graph.md)).
- **Sistem tidak memutus sengketa.** Tak ada mekanisme yang membatalkan
  transaksi, menahan dana, atau menyatakan pihak yang benar secara otoritatif.
