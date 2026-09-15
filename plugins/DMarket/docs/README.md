# DMarket — Ekosistem Jual-Beli P2P DLabsOS — Index

DMarket adalah **kernel commerce + dua vertikal**: lisensi digital (sebagian
besar sudah berjalan) dan barang fisik antar peer (masih desain). Konsep dan
batas tanggung jawabnya: [`02-ecosystem-concept.md`](02-ecosystem-concept.md).

Mesin lisensinya sendiri — rantai kepercayaan, license chain, delivery, gerbang
runtime — tinggal di core (`docs/00-reference/60-licensing/`), karena setiap node
membawa gerbangnya. Yang ada di folder ini adalah pasarnya.

- **Kenapa ada**: lisensi DLabsOS yang tak bergantung server pusat yang harus
  selalu online, dengan pembayaran manual lewat penjual dan jalur reseller;
  lalu platform jual-beli P2P yang juga menampung barang fisik, dengan pencarian
  penjual lewat jaringan P2P.
- **Fondasi yang di-reuse** (baca dulu kalau menyentuh transport): CA komunitas
  + relay + pola sync P2P di `docs/00-reference/50-workspace/70-p2p/` di core,
  plus fabric generik `docs/10-planning/30-p2p-mesh-fabric.md` di core.
- **Batas reuse**: raw `DocStore`/`ctx.p2p.doc()` DILARANG jadi ledger/katalog
  authoritative (persist-before-validation). Dipakai store tervalidasi
  (`LicenseStore`/`MarketStore`), tapi tetap reuse iroh gossip, ALPN, relay,
  identity, dan pola catch-up `NeighborUp`.

## Peta klaster

**Kernel commerce** — dipakai kedua vertikal, file di root folder ini:

| # | File | Ringkasan |
|---|---|---|
| 1 | [`00-overview.md`](00-overview.md) | Positioning, peran/mode, peta komponen, scope. |
| 2 | [`02-ecosystem-concept.md`](02-ecosystem-concept.md) | **Mulai di sini** — dua vertikal, siapa boleh jualan, model pendapatan, batas tanggung jawab, sifat search P2P. |
| 3 | [`05-invariants-lintas-vertikal.md`](05-invariants-lintas-vertikal.md) | Invariant WAJIB/DILARANG: trust, ledger, key, privasi. |
| 5 | [`15-threat-model.md`](15-threat-model.md) | Ancaman & mitigasi (key bocor, replay, fork, clock-tamper, spam/sybil marketplace). |
| 6 | [`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md) | Katalog signed, feed global vs feed per-penjual, search fan-out P2P. |
| 7 | [`35-order-protocol.md`](35-order-protocol.md) | Mailbox terenkripsi, skema order wire, alur order→approve→deliver. |
| 8 | [`38-reputation-and-trust-graph.md`](38-reputation-and-trust-graph.md) | `TradeReceipt`, skor lokal berbobot trust graph, anti-sybil. |
| 9 | [`40-package-delivery.md`](40-package-delivery.md) | Modul `Catalog/`+`Package/`, jalur byte artifact, dan aturan "buyer menarik, penjual tidak mendorong". |
| 10 | [`55-policy-and-operations.md`](55-policy-and-operations.md) | Terms, reseller agreement, refund/privasi/accounting, tanggung jawab penjual. |
| 11 | [`60-decision-register.md`](60-decision-register.md) | Decision register (locked), default v1, gate, risiko residu. |
| 12 | [`70-next-steps.md`](70-next-steps.md) | Urutan implementasi berfase dengan exit criteria. |

**Vertikal:**

| Folder | Isi | Status |
|---|---|---|
| `docs/00-reference/60-licensing/` (core) | Mesin lisensi: license forest, replikasi, reseller, lifecycle, delivery, gerbang runtime. | Sebagian besar berjalan |
| [`52-marketplace/`](52-marketplace/README.md) | Barang fisik antar peer: listing self-signed, pemenuhan & sengketa, verified badge. | Berjalan kecuali verified badge |

## Keputusan inti (ringkas)

Vertikal **lisensi**:

1. Lisensi DLabsOS core = **lifetime**; plugin/widget = lifetime atau subscription.
2. Device-binding lewat **node pubkey P2P (iroh identity)** yang sudah ada.
3. Revocation & ledger menyebar via **gossip + catch-up P2P**, bukan server pusat.
4. Signing/encryption reuse primitif yang sudah ada; Argon2id khusus KDF key wrapping.
5. Fungsi operasional DMarket dipecah jadi **plugin granular per fungsi**.
6. LicenseChain = **forest hash-chain per-issuer**, content-addressed.
7. Root of trust = **M-of-N multisig dingin**; penjualan harian oleh operational signer.
8. Release package ditandatangani **key terpisah** dari license issuer.
9. Tiap plugin DMarket = **system plugin protected**, tak butuh lisensi.
10. **Pembayaran 100% manual**, di luar sistem. Tak ada payment gateway.

Ekosistem & vertikal **marketplace**:

11. **Listing self-signed, permissionless** — siapa saja boleh berjualan, tanpa
    cert dari DLabs. DLabs bukan gerbang penjual.
12. **Verified badge berbayar** sebagai fitur premium — cert bermasa-berlaku
    lewat ceremony yang sudah ada; menyatakan identitas diperiksa, **bukan**
    jaminan barang.
13. **Kepercayaan lewat reputasi ber-tanda tangan + web of trust**, skor
    dihitung **lokal**. Tanpa escrow, tanpa arbitrase, tanpa skor global.
14. Marketplace memakai **feed per-penjual + search fan-out**, bukan feed
    katalog global (yang tetap dipakai vertikal lisensi).

Alasan lengkap tiap keputusan: [`60-decision-register.md`](60-decision-register.md).

## Bahasa normatif

- **WAJIB / DILARANG** = invariant keselamatan/integritas — tak boleh dilanggar implementasi.
- **Default v1** = parameter awal yang boleh diubah lewat policy version baru.
- **Gate** = pekerjaan operasional/security yang harus lulus sebelum fase lanjut.

## Keputusan lengkap (alternatifnya sudah ditolak)

Keputusan platform ada di core (`docs/ADR.md`); yang di bawah milik pasar.

| # | Keputusan | Kenapa · yang ditolak | Rujukan |
|---|---|---|---|
| ADR-310 | Penerbitan cert lewat **antrean dua-fase** di `DMarketOps` untuk keempat tipe cert; alur atomik satu-submit dihapus, validasi per-tipe di `Issuance\CertFieldSpec`, pengajuan lewat interface `SigningRequestQueue`. | HTTP internal antar-plugin ditolak (CSRF/`Sec-Fetch-Site`, kehilangan transaksi); validasi ditaruh di kit supaya tak ikut hilang bersama controller yang dihapus. | `plugins/DMarketOps/README.md` |
| ADR-331 | Pembayaran 100% manual/out-of-band; bukti bayar local-only; refund manual + revoke. | Tak ada payment gateway di jalur transaksi. | `35-order-protocol.md` |
| ADR-332 | Terms versioned by hash, mengalir `ProductDefinition`→`OrderRequest`→`LicensePayload`; hash reseller agreement menempel di cert; teks final wajib review profesional. | Persetujuan harus bisa dibuktikan terhadap versi teks tertentu. | `55-policy-and-operations.md` |
| ADR-333 | Transport order = mailbox P2P terenkripsi generik. | Broadcast lewat DocStore ditolak (order bukan objek publik) dan JSON lewat DChat ditolak (mencampur pesan domain ke riwayat chat). | `35-order-protocol.md` |
| ADR-335 ⚠ | Katalog: `ProductDefinition` ditandatangani operational signer, `VendorOffer` ditandatangani penjual dan punya masa berlaku; harga bukan entitlement. | — | `32-market-catalog-and-discovery.md` |
| ADR-336 ⚠ | Cert/binding/governance event = objek publik yang bisa di-resolve sebelum pembelian; offer tanpa cert masuk quarantine, buyer memverifikasi offer→root sebelum order. | — | `32-market-catalog-and-discovery.md` |
| ADR-337 | Fungsi operasional dipecah jadi plugin satu-fungsi (`DMarketGovernance`, `DMarketCatalog`, `DMarketOrderApproval`, `DMarketResellerAdmin`, `DMarketReleasePublishing`, `DMarketOps`); dashboard agregator dihapus, bukan jadi plugin ke-7. | Information architecture tiap role/fungsi beda jauh; window & dock terpisah lebih jelas daripada mode-pill yang menukar seluruh layar. Signer pill diduplikasi antar-plugin (±56 baris) ketimbang menambah kopling lewat layer inti. | `00-overview.md`, README tiap plugin |
| ADR-340 | DMarket diposisikan sebagai ekosistem jual-beli P2P dengan **dua vertikal** (lisensi digital, barang fisik) di atas satu kernel commerce. | Bukan lagi "toko lisensi DLabs"; klaster dokumen dipecah mengikuti pembagian ini, isi vertikal lisensi tak berubah. | `02-ecosystem-concept.md` |
| ADR-341 | Listing marketplace **self-signed & permissionless**, ditandatangani merchant key lokal penjual, tanpa cert dari DLabs. | "Wajib cert DLabs" ditolak: menjadikan DLabs gerbang de facto tiap penjual, tak bisa diskalakan, dan menarik tanggung jawab atas siapa yang disetujui. Konsekuensi diterima: penyaringan pindah ke sisi penerima. | `52-marketplace/00-listing-and-seller.md` |
| ADR-342 | Kepercayaan barang fisik lewat reputasi ber-tanda tangan + web of trust, skor dihitung lokal per-node berbobot jarak sosial. | Skor global ditolak (butuh otoritas penghitung = server pusat sekaligus target manipulasi) dan escrow pihak ketiga ditolak (mengembalikan perantara + urusan hukum penampungan dana). Yang dibangun biaya reputasi, bukan jaminan. | `38-reputation-and-trust-graph.md` |
| ADR-343 | Verified badge berbayar sebagai fitur premium = cert bermasa-berlaku lewat ceremony dan jalur order yang sudah ada. | Nol mekanisme pembayaran/verifikasi baru; badge menyatakan identitas pernah diperiksa dan dilarang ditampilkan sebagai jaminan barang/pengiriman/uang kembali. | `52-marketplace/20-verified-badge.md` |
| ADR-344 | Katalog marketplace disebar lewat feed per-penjual + query fan-out; feed global tetap dipakai vertikal lisensi. | Feed global membuat tiap node menyimpan & menggosipkan seluruh listing sedunia — biaya tumbuh mengikuti jumlah listing, bukan minat pemakai, dan satu penerbit agresif membebani jaringan. | `32-market-catalog-and-discovery.md` |
| ADR-345 | Hasil pencarian P2P diakui tak pernah lengkap dan tak pernah netral; peringkat wajib berbobot trust dan UI dilarang menyajikannya sebagai daftar lengkap penawaran. | Jangkauan terbatas kenalan; tanpa bobot trust, peringkat dikuasai pembuat listing terbanyak. | `02-ecosystem-concept.md`, `32-market-catalog-and-discovery.md` |
| ADR-346 | DLabs bukan operator marketplace: tanpa escrow, tanpa arbitrase, tanpa komisi transaksi; kewajiban pajak/perizinan ada pada penjual. | Secara arsitektur DLabs memang tak berada di jalur transaksi; sistem dilarang dirancang/dipasarkan sebagai sarana menghindari pelaporan. | `02-ecosystem-concept.md`, `55-policy-and-operations.md` |
| ADR-347 | Tiga langkah pertama order dipakai bersama (`Request→Accepted→PaymentReported`), ujungnya beda per vertikal; `OrderService::approve()` dipecah per vertikal. | Menambah cabang barang-fisik ke dalam alur penerbitan entitlement ditolak — penerbitan lisensi tak boleh berbagi cabang dengan pengiriman barang. | `35-order-protocol.md`, `52-marketplace/10-fulfillment-and-disputes.md` |
| ADR-348 | Vertikal marketplace punya wire object sendiri (`ListingOrderRequest`/`ListingOrderAccepted`), bukan menumpang objek order lisensi. | Objek bersama membawa lima field khas lisensi yang tak berarti untuk barang fisik — menumpanginya berarti menandatangani field berisi kebohongan sopan. Yang tetap bersama: `PaymentReported`, `OrderMessenger`, tabel & state machine order. | `52-marketplace/10-fulfillment-and-disputes.md` §7 |
| ADR-349 | PII barang fisik (alamat/nama/telepon/resi) hanya lewat mailbox terenkripsi sesudah `Accepted`, tak pernah masuk feed/broadcast. | Perluasan invariant privasi pembayaran yang sudah terbukti. | `05-invariants-lintas-vertikal.md` §10 |
| ADR-350 | Alamat pembeli dikirim atas **aksi eksplisit pembeli** sesudah `Accepted`, bukan otomatis; yang menempel di objek bertanda tangan hanya `contact_hash`. | Kalau otomatis, pengungkapan data pribadi dipicu aksi penjual dan pembeli tak sempat mundur setelah melihat harga+ongkir final. | `52-marketplace/10-fulfillment-and-disputes.md` §3 |
| ADR-351 | Retensi PII pesanan 90 hari sejak order mencapai ujungnya, purge manual (`market:order:purge-contact`), menyisakan hash. | Cukup panjang untuk sengketa yang muncul belakangan, cukup pendek untuk bukan arsip; manual karena penghapusan data lebih baik dijalankan sadar. | `52-marketplace/10-fulfillment-and-disputes.md` §6 |
| ADR-352 | `Shipped` boleh tanpa resi; pembatalan sepihak penjual sesudah pembayaran dilaporkan = `Disputed`, tanpa status `RefundClaimed` baru. | Mewajibkan resi mengecualikan antar-sendiri/COD yang justru paling cocok di sini; status refund menyiratkan sistem mengurus pengembalian dana padahal tak ada dana lewat sini. | `52-marketplace/10-fulfillment-and-disputes.md` §6 |
| ADR-353 | Anti-sybil pakai plafon **total** untuk seluruh penyaksi di luar trust graph (`STRANGER_TOTAL_CAP`, default 0,5), bukan bobot kecil per-orang. | Bobot kecil per-penyaksi terbukti gagal saat uji sybil: 1.000 identitas × 0,05 = dua puluh kali bobot satu kontak tepercaya. | `38-reputation-and-trust-graph.md` §4 |
| ADR-354 | Veto kesaksian buruk diterima sebagai batas: bobot penuh menuntut dua tanda tangan, klaim sepihak tetap tersimpan & tampil tapi **tidak** menurunkan skor. | Menurunkan skor atas klaim sepihak membuka pintu fitnah yang lebih murah daripada masalah yang ditutupnya. | `38-reputation-and-trust-graph.md` §8 |
| ADR-355 | Receipt kesaksian terbit di feed penyaksi **dan** feed pihak yang dinilai. | Supaya yang dinilai tak jadi kurator penilaian atas dirinya, sekaligus tetap mudah ditemukan; objek content-addressed jadi tak ada duplikasi bagi yang mengikuti keduanya. | `38-reputation-and-trust-graph.md` §7 |
| ADR-356 | Reputasi masuk peringkat sebagai pengali lembut (`clamp(1 + 0.3×skor, 0.4, 1.6)`), bukan gerbang; penjual tanpa kesaksian tak dihukum. | Ketiadaan skor bukan tanda buruk; menghukumnya mengunci penjual baru selamanya. | `38-reputation-and-trust-graph.md` §6 |
| ADR-357 | Jawaban pencarian pulang **reverse-path** lewat perelay, bukan langsung dari peer jauh ke peminta. | Bukan pilihan gaya: `send_mailbox` butuh `enc_pubkey` penerima dari store kontak, jadi peer 2-hop memang tak bisa mengirim ke yang belum mengenalnya. Perelay bisa menyembunyikan hasil tapi tak bisa mengarang; endpoint peminta ikut terlindung. | `32-market-catalog-and-discovery.md` |
| ADR-358 | Hasil pencarian tinggal di tabel fana `dmarket_search_results`, bukan di store listing; perpindahan ke store hanya lewat `merchant:follow`. | Store listing berarti "penjual yang kupilih untuk kuikuti" — gerbang itu satu-satunya kendali banjir milik penerima, dan hilang artinya kalau tiap pencarian ikut mengisinya. | `32-market-catalog-and-discovery.md` |
| ADR-359 | `online_peers` dipakai sebagai prioritas pengiriman query, bukan syarat penyaringan. | Penyaringan ketat membuat pencarian jadi no-op senyap bagi node yang belum berlangganan feed siapa pun (nilai itu berasal dari keanggotaan topic gossip). Peer mati tak merugikan: jawabannya sekadar tak datang. | `32-market-catalog-and-discovery.md` |
| ADR-360 | Vertikal barang = paket & window sendiri (`DMarketGoods`), terpisah dari App Store. Kalimat wajib dokumen tetap dikirim server sebagai data, bukan dihafal komponen. | Jaminannya berbeda tajam — bercert-berantai vs self-signed, entitlement vs serah-terima, dan sengketa yang **dicatat bukan diputus**. Satu window untuk dua-duanya memberi pemakai alasan mengira jaminannya sama, dan barang self-signed dilarang diberi penanda yang bisa dikira badge terverifikasi. **menggantikan:** "Kedua vertikal dalam satu plugin, dipisah visual & bahasa" — pemisahan di dalam satu layar terbukti menuntut disiplin yang tak bisa ditegakkan mesin. | `plugins/DMarketGoods/README.md` |
| ADR-363 | Sisi PEMBELI dan sisi PENERBIT dipisah kelas: `LicenseOrderInbox` + `VaultPayloads` (paket `DMarket`) versus `LicenseOrderApproval` + `Issuance/*` (paket `DMarketIssuance`). Core menyediakan `NoPayloadVault` sebagai binding bawaan `PayloadVault`. | Selama keduanya satu kelas, App Store yang dikirim ke pembeli menuntut mesin penerbitan yang tak pernah terpasang di mesinnya. Vault kosong menggeser entitlement ke arah AMAN: tanpa payload privat, renew/migrate tak terbaca (ADR-362), jadi lisensi tampak habis lebih awal — bukan tampak hidup lebih lama. | `00-reference/60-licensing/README.md` |

**menggantikan:**

- ADR-360 menggantikan "kedua vertikal dalam satu plugin DMarket".
- ADR-337 menggantikan "website vs plugin" dan "plugin per role".
- ADR-310 menggantikan "pendaftaran key atomik (plugin DMarketKeyRegistration)".

### Default v1 pasar

| Parameter | Default |
|---|---|
| Reseller base quota | Ditentukan per cert; tidak ada global default bisnis. |
| Mailbox order TTL | 30 hari; license delivery 90 hari. |
| Offer validity | Maksimal 30 hari sebelum perlu publish offer baru. |
| Retensi PII pesanan | 90 hari sejak order mencapai ujungnya, purge manual. |

### Risiko residu yang diterima

- Sengketa pembayaran/chargeback di luar protokol — tak ada escrow maupun arbitrase.
- Metadata relay tetap mengungkap sender, recipient, waktu, dan ukuran kira-kira.
- Pencarian P2P tak pernah lengkap dan tak pernah netral.
