# Threat model vertikal marketplace

Vertikal barang fisik memindahkan taruhan: yang dilindungi bukan lagi integritas
entitlement, tapi **pembeli yang menyerahkan uang dan alamatnya**. Karena listing
permissionless dan tak ada escrow, sebagian besar ancaman di bawah **tak punya
mitigasi teknis penuh** — yang ada hanya peredam. Itu konsekuensi sadar dari
[`02-ecosystem-concept.md`](02-ecosystem-concept.md), bukan lubang yang belum
sempat ditambal. Threat model vertikal lisensi ada di core:
`docs/00-reference/60-licensing/10-trust-chain.md`.

| Ancaman | Dampak | Peredam v1 | Risiko sisa |
|---|---|---|---|
| Banjir listing (spam) | Hasil pencarian dikuasai penerbit terbanyak | Kendali di sisi penerima: simpan hanya jawaban atas query sendiri + kuota per-jawaban, urutan berbobot trust graph, blokir per-`endpoint_id` | Node yang agresif mengikuti banyak penjual tetap bisa dibanjiri. |
| Sybil reputasi | Skor palsu | Bobot ~0 untuk penyaksi di luar trust graph; `TradeReceipt` wajib terikat order nyata | Attacker yang berhasil masuk lingkaran kontak korban tetap berbobot. |
| Kolusi cincin ulasan | Reputasi dibangun tanpa transaksi nyata | Receipt dua-signature + `order_ref_hash` | Cincin yang benar-benar bertransaksi kecil-kecilan tak terbedakan. |
| Pemerasan lewat ancaman ulasan buruk | Penjual ditekan | Receipt sepihak berbobot ~0 | Tekanan sosial tetap efektif di lingkaran kecil. |
| Penjual ambil uang, tak kirim barang | Kerugian langsung pembeli | Reputasi + badge berbayar menaikkan ongkos penipuan | **Tidak ada escrow** — pihak yang bayar duluan menanggung penuh. |
| Alamat pembeli bocor/disalahgunakan | Bahaya fisik, bukan cuma data | PII hanya lewat mailbox terenkripsi, tak pernah masuk feed; retensi terbatas; tak ada tombol "bagikan detail pesanan" | Penerima sah bisa menyalin & menyebarkan di luar sistem. |
| Badge dikira jaminan | Pembeli lengah | Bahasa UI normatif + penjelasan satu ketukan (invariant lintas vertikal §10) | Persepsi pengguna tak bisa dipaksa oleh dokumen. |
| Listing menawarkan barang ilegal | Masalah hukum penjual & reputasi jaringan | Tak ada filter pusat; blokir lokal per-node | Sistem memang tak menyaring; tanggung jawab ada di penjual. |
| Foto listing dipalsukan/dicuri | Menyesatkan pembeli | Hash media mengikat byte ke listing (anti-tukar), bukan anti-jiplak | Byte asli milik orang lain tetap bisa dipasang. |


## Bukan target keamanan

- mencegah penjual menipu pembeli — tak ada escrow maupun arbitrase, hanya biaya
  reputasi;
- memverifikasi bahwa barang fisik ada, legal, atau sesuai deskripsi;
- menyaring listing berdasarkan isi.
