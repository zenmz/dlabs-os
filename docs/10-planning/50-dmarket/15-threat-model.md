# Threat Model DMarket & Lisensi v1

> Bagian dari klaster [`README.md`](README.md). Targetnya integritas entitlement
> dan pembatasan kerusakan, **bukan** DRM keras terhadap owner device yang punya
> akses root/debugger.

## Aset yang dilindungi

- root shares dan operational/reseller private keys;
- hak menerbitkan, memperpanjang, memigrasi, dan mencabut lisensi;
- kuota serta scope produk reseller;
- binding license→device;
- histori event lisensi dan status revoke;
- privasi order/bukti pembayaran;
- **PII pembeli marketplace** (nama, alamat, telepon, resi) — aset paling
  sensitif di klaster ini sejak vertikal barang fisik masuk (2026-08-06).

## Matriks ancaman

| Ancaman | Dampak | Mitigasi v1 | Risiko sisa |
|---|---|---|---|
| File key reseller dicuri | Lisensi palsu diterbitkan | Argon2id+machine-id AEAD wrap, quota, sequence/fork detect, revoke cert | Full machine compromise dapat membaca machine-id & menangkap passphrase. |
| Laptop admin dikuasai | Issue/revoke skala besar | Admin key bukan root; cert dapat dicabut root council; monitoring volume | Kerusakan sebelum revoke menyebar tetap mungkin. |
| Satu root share hilang | Governance terganggu | 2-of-3, backup+restore drill | Hilang 2 share = recovery luar protokol/build baru. |
| Dua root share berkolusi | Ambil alih governance | Pemisahan pemegang/device/lokasi + ceremony log | Threshold compromise tetap fatal; tak bisa dihapus dengan software. |
| Reseller menerbitkan paralel dari key hasil copy | Double sequence/fork | Chain per issuer + duplicate sequence = fork evidence, suspend cert | Sebelum node melihat kedua cabang, masing-masing cabang bisa tampak valid sementara. |
| Reseller melewati kuota pada partition | Oversell | Fail-closed kalau chain issuer tidak punya contiguous head/freshness; quota per cert | Offline verifier yang benar-benar terisolasi tak tahu cabang lain. |
| CRDT overwrite event | Histori hilang | Content-addressed immutable keys, bukan `block:{index}` shared | DoS storage masih mungkin. |
| Replay event/cert dari network lain | Entitlement palsu | `network_id`, object type, root epoch, domain separation | — |
| Buyer copy file lisensi ke device lain | Pembajakan | Binding ke iroh node pubkey; verifier bandingkan identity lokal | Attacker root bisa patch verifier/binary. |
| Signer pubkey disangka endpoint P2P | Order dial ke pihak salah/tak bisa dienkripsi | `SignerEndpointBinding` (signature signer key saja sejak opsi (a) 2026-07-30, lihat `10-trust-chain.md`) mengikat signer ke iroh endpoint + X25519 key; kepemilikan endpoint dibuktikan operasional (order gagal dial kalau endpoint palsu) | Binding stale perlu rotasi/publish baru; endpoint_id palsu baru ketahuan saat order benar-benar dicoba dial, bukan saat binding diverifikasi. |
| Plugin lokal malicious memanggil signer | Issue/revoke tanpa niat operator | No arbitrary-sign API, token channel non-CORS via Laravel, domain validation, re-auth high-risk, issuer workstation trusted-only | Same-origin plugin tanpa sandbox + key unlocked tetap risiko; device issuer harus hardened. |
| Buyer ubah jam sistem | Subscription tak expired | Last-seen signed-event time + monotonic rollback warning; optional freshness requirement | Offline-first berarti tak ada trusted server time; bypass tetap mungkin. |
| Buyer reinstall | Lisensi "hilang" | Flow migrate manual dengan bukti order/license lama | Butuh admin/reseller reachable pada akhirnya. |
| Fake revoke disebarkan peer | Fitur terkunci | Verify signature/capability; invalid event ditolak | Flood invalid event = DoS. |
| Root/issuer key rotation membatalkan histori | Semua lisensi mati | Cert dicek terhadap epoch saat event diterbitkan; rotation chain mempertahankan epoch lama | Implementasi time/epoch bug berbahaya, wajib test vector. |
| Order/bukti transfer bocor ke mesh | Data pribadi bocor | Order direct/relay encrypted; ledger hanya hash referensi opsional | Proxy tetap melihat metadata sender→recipient seperti relay v1. |
| Vendor mengaku order belum dibayar | Sengketa bisnis | Log lokal + order id + payment reference hash | Sistem bukan escrow; tak menyelesaikan sengketa fiat. |
| Malicious plugin bypass UI gating | Fitur premium gratis | Kernel verifier/API + optional server-side capability gate | Source tersedia + attacker root tetap bisa patch. |
| Rollback ledger ke snapshot lama | Revoke hilang | Simpan highest verified heads/checkpoints; rollback alarm; gossip catch-up | Restore backup lama saat offline bisa tampak valid sampai sync. |

## Ancaman vertikal marketplace (2026-08-06)

Vertikal barang fisik memindahkan taruhan: yang dilindungi bukan lagi integritas
entitlement, tapi **pembeli yang menyerahkan uang dan alamatnya**. Karena listing
permissionless dan tak ada escrow, sebagian besar ancaman di bawah **tak punya
mitigasi teknis penuh** — yang ada hanya peredam. Itu konsekuensi sadar dari
[`02-ecosystem-concept.md`](02-ecosystem-concept.md), bukan lubang yang belum
sempat ditambal.

| Ancaman | Dampak | Peredam v1 | Risiko sisa |
|---|---|---|---|
| Banjir listing (spam) | Hasil pencarian dikuasai penerbit terbanyak | Kendali di sisi penerima: simpan hanya jawaban atas query sendiri + kuota per-jawaban, urutan berbobot trust graph, blokir per-`endpoint_id` | Node yang agresif mengikuti banyak penjual tetap bisa dibanjiri. |
| Sybil reputasi | Skor palsu | Bobot ~0 untuk penyaksi di luar trust graph; `TradeReceipt` wajib terikat order nyata | Attacker yang berhasil masuk lingkaran kontak korban tetap berbobot. |
| Kolusi cincin ulasan | Reputasi dibangun tanpa transaksi nyata | Receipt dua-signature + `order_ref_hash` | Cincin yang benar-benar bertransaksi kecil-kecilan tak terbedakan. |
| Pemerasan lewat ancaman ulasan buruk | Penjual ditekan | Receipt sepihak berbobot ~0 | Tekanan sosial tetap efektif di lingkaran kecil. |
| Penjual ambil uang, tak kirim barang | Kerugian langsung pembeli | Reputasi + badge berbayar menaikkan ongkos penipuan | **Tidak ada escrow** — pihak yang bayar duluan menanggung penuh. |
| Alamat pembeli bocor/disalahgunakan | Bahaya fisik, bukan cuma data | PII hanya lewat mailbox terenkripsi, tak pernah masuk feed; retensi terbatas; tak ada tombol "bagikan detail pesanan" | Penerima sah bisa menyalin & menyebarkan di luar sistem. |
| Badge dikira jaminan | Pembeli lengah | Bahasa UI normatif + penjelasan satu ketukan ([`05-design-invariants.md`](05-design-invariants.md) §10) | Persepsi pengguna tak bisa dipaksa oleh dokumen. |
| Listing menawarkan barang ilegal | Masalah hukum penjual & reputasi jaringan | Tak ada filter pusat; blokir lokal per-node | Sistem memang tak menyaring; tanggung jawab ada di penjual. |
| Foto listing dipalsukan/dicuri | Menyesatkan pembeli | Hash media mengikat byte ke listing (anti-tukar), bukan anti-jiplak | Byte asli milik orang lain tetap bisa dipasang. |

## Fail-closed vs fail-open

| Operasi | Saat state stale/ambigu | Alasan |
|---|---|---|
| Membuka fitur lifetime yang sebelumnya verified | **Grace local** dengan indikator stale | Offline-first; expiry tidak relevan, revoke eventual memang diterima. |
| Membuka subscription | Grace terbatas hanya bila local expiry belum lewat | Menghindari false lock saat mesh sementara mati. |
| Issue/renew/migrate/top-up/revoke | **Fail-closed** | Aksi mengubah hak; butuh head issuer/governance kontinu dan tidak fork. |
| Import cert/event baru | Simpan sebagai quarantined, jangan aktifkan | Boleh menunggu missing parent/cert/checkpoint. |
| Unknown schema/root epoch | **Fail-closed** | Downgrade/confusion risk. |

## Bukan target keamanan v1

- mencegah owner device mem-patch binary/verifier;
- mendeteksi debugger, VM, cloning disk penuh, atau emulasi machine-id;
- menyembunyikan fakta bahwa dua node bertransaksi (metadata relay);
- memastikan jam UTC terpercaya tanpa konektivitas;
- menyelesaikan chargeback/refund/perselisihan pembayaran;
- mencegah penjual menipu pembeli (tak ada escrow/arbitrase — hanya biaya
  reputasi);
- memverifikasi bahwa barang fisik ada, legal, atau sesuai deskripsi;
- menyaring listing berdasarkan isi.
