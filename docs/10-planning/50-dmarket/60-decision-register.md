# Gate Operasional — DMarket & Lisensi

> Bagian dari klaster [`README.md`](README.md).
>
> **Keputusan, alasan, dan default v1 tidak lagi di sini** — semuanya pindah ke
> [`../../ADR.md`](../../ADR.md) (§3 Lisensi & DMarket, termasuk tabel *Default v1*
> dan *Risiko residu yang diterima*). Yang tinggal di dokumen ini hanya **gate**:
> kriteria yang harus terbukti lulus, bukan pilihan yang pernah diambil.
>
> Nama file dipertahankan supaya acuan dari kode & README paket tidak putus.

## C. Gate yang harus lulus

### G1 — Canonical crypto specification

- Canonical bytes/test vectors lintas Rust/PHP/JS untuk semua signed object.
- Domain separation, network id, schema rejection, root threshold verification.
- Root rotation old+new dual-threshold.
- SignerEndpointBinding harus gagal bila salah satu signature/key diganti.
- Mutation test: satu bit berubah → verify gagal.

### G2 — Ledger/fork/CRDT chaos

- Dua reseller append paralel tanpa conflict key.
- Snapshot merge urutan acak menghasilkan set event sama.
- Invalid put/delete tidak pernah masuk authoritative store; wire delete tidak ada.
- Missing parent/ref → quarantine lalu otomatis valid setelah data datang.
- Same issuer+sequence dua hash → fork terdeteksi, tidak ada LWW winner.
- Same `authority_id`+`authority_sequence` dua hash → **governance fork**
  terdeteksi (bukan hanya issuer fork); cabang quarantine, tak ada auto-pick.
- Authority genesis: event `authority_sequence=1/prev=null`; event dari cert
  yang belum tiba masuk quarantine lalu valid setelah `cert-issue` datang.
- Dua `root:epoch` aktif tanpa `root-rotate` penghubung ditolak.
- Rollback local store memicu high-water alarm.
- Rebuild state dari genesis sama dengan materialized cache.

### G3 — Quota dan delegation

- Issue ke quota tepat diterima; quota+1 ditolak.
- Top-up idempoten; duplicate ref tidak dihitung dua kali.
- Renew/migrate tidak menambah `issue_counter`.
- Product/kind/term di luar cert ditolak.
- Revoke `none`, `from_issue_counter`, `all` sesuai scope.
- Action tanpa capability di cert ditolak (mis. reseller memakai `license.revoke.any`).
- Cascade `all` tanpa threshold root signatures ditolak walau cert punya
  `reseller.revoke.cascade`; `reseller.issue` oleh operational tanpa grant ditolak.
- Backdated event setelah revoke cutoff tidak lolos hanya karena timestamp lama.

### G4 — License lifecycle

- Issue lifetime/subscription, renew before/after expiry, migrate, revoke.
- Crash sebelum/sesudah sign/publish/delivery tetap satu license issue.
- Competing successor memicu quarantine; privileged revoke menang.
- Device pubkey mismatch menolak entitlement.
- LicenseBundle cukup untuk offline import tanpa vendor online.

### G5 — Key operation

- Key file plaintext tidak pernah muncul.
- Argon2id wrong passphrase/machine-id/AAD gagal.
- Rewrap passphrase mempertahankan pubkey.
- Operational device loss → key/cert rotation drill.
- Root 2-of-3 ceremony + backup/restore per share.
- Browser tak dapat memanggil privileged signer endpoint langsung lewat CORS.
- Memory/log audit tidak membocorkan passphrase/private key.

### G6 — Mailbox/order

- Direct, recipient offline→relay→delivery, duplicate delivery, receipt retry.
- DMarket envelope tidak muncul di DChat history.
- Order state transition invalid/replay ditolak.
- Payment proof tidak masuk global docs/ledger.
- Approve idempoten menghasilkan satu event/license.

### G7 — Runtime enforcement

- Plugin/widget loader gate + backend middleware konsisten.
- Daemon mati/unknown → premium fail-closed, DMarket/recovery tetap bisa dibuka.
- Trial bukan fallback error.
- Clock rollback/expired/revoked/stale UX jelas.
- Attacker mengubah frontend flag tidak membuka backend capability.

### G7b — Package supply chain

- Modified ZIP/manifest/hash/signature/platform/compat mismatch ditolak.
- Reseller key tidak dapat membuat valid PackageRelease.
- P2P/HTTPS/manual mirror menghasilkan decision identik untuk bytes sama.
- Interrupted install rollback; duplicate blob/license delivery idempoten.
- DMarket protected tetap dapat dibuka pada core restricted mode.

**Status 2026-08-07: LULUS**, dibuktikan pembelian sungguhan `plugin:dhalo` lintas
dua `p2pd` (order → lisensi → byte → terpasang → `LicenseGate` terbuka), plus
kontra-uji byte diutak-atik ditolak dan DMarket menolak dicopot. Dua temuan dari uji
itu tercatat di [`50-license/40-package-delivery.md`](50-license/40-package-delivery.md)
§"Rantai penuh terbukti + dua temuan" — yang kedua (**pencabutan lisensi belum
menutup gerbang tanpa penjual mengirim ulang bundle**) masih terbuka dan wajib
diselesaikan sebelum G8, karena drill revoke ada di kriteria closed pilot.

### G8 — Closed pilot

- Satu admin, minimal dua reseller, beberapa buyer lintas macOS/Windows/Linux.
- Simulasi offline 7 hari, catch-up, revoke, fork key copy, reinstall migration.
- Root/admin/reseller key-loss tabletop.
- Tidak ada critical/high security finding sebelum penjualan nyata.

### G9 — Commercial readiness

- Terms/EULA/privacy/reseller agreement direview profesional.
- Refund/migration/support/accounting/retention policy operasional final.
- Buyer export accepted terms + license backup; seller export accounting record.
- Payment proof purge/legal hold dan incident contact drill lulus.
