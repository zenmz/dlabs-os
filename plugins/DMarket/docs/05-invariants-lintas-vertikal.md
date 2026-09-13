# Invariant lintas vertikal

Berlaku untuk vertikal lisensi **dan** marketplace
([`02-ecosystem-concept.md`](02-ecosystem-concept.md)). Invariant khusus vertikal
lisensi ada di core: `docs/00-reference/60-licensing/40-invariants.md`.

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
