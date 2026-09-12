# Listing & Identitas Penjual

> Bagian dari [`README.md`](README.md). Kernel katalog/discovery yang dipakai:
> [`../32-market-catalog-and-discovery.md`](../32-market-catalog-and-discovery.md).

## 1. Identitas penjual = merchant key lokal

> **KOREKSI (2026-08-06, saat M1 diimplementasikan).** Versi awal dokumen ini
> menulis listing ditandatangani **endpoint key iroh penjual**. Itu tak bisa
> dilakukan: private key iroh hanya hidup di proses daemon Rust, dan
> [`../15-threat-model.md`](../15-threat-model.md) melarang API arbitrary-sign.
> Gap yang sama pernah ditemukan untuk buyer (order protocol) dan diselesaikan
> dengan role KeyVault tersendiri — pola itu yang dipakai di sini.

Penjual **tidak** mendaftar ke siapa pun. Identitasnya adalah **merchant key**
lokal (role KeyVault `merchant`, envelope Argon2id machine-bound seperti role
lain), dan listing ditandatangani key itu.

`seller_endpoint_id` di dalam listing adalah **klaim**, bukan fakta yang
dibuktikan kriptografis. Kebenarannya terbukti **secara operasional**: endpoint
palsu berarti tak ada order yang pernah sampai ke siapa pun. Preseden yang sama
sudah dipakai `SignerEndpointBinding` dan `BuyerReplyAddress`.

Konsekuensi yang harus disadari implementasi:

- **Kehilangan merchant key = kehilangan identitas & reputasi**, bukan reinstall.
  Ini kabar baik dibanding rancangan awal: key bisa dicadangkan, sedangkan
  identitas endpoint hangus tiap reinstall. Tak ada jalur `migrate` — tak ada
  otoritas yang berhak memindahkan reputasi seseorang.
- Satu merchant key boleh dipakai dari endpoint yang berbeda (mis. setelah
  reinstall); yang berubah cuma alamat kontaknya, sejarahnya ikut.
- Nama tampilan penjual **bukan** identitas. Ia mutable, tak unik, dan DILARANG
  jadi dasar keputusan apa pun. Yang unik hanya `seller_signer_pubkey`.
- Nama tampilan marketplace terpisah dari `p2p_nickname` DChat kalau nanti perlu
  — jangan otomatis mewarisi, pola pemisahan ini sudah pernah diputuskan untuk
  nickname P2P.

## 2. Objek `Listing`

> **TERIMPLEMENTASI (M1, 2026-08-06)** — `App\Plugins\DMarketGoods\Listing\Listing` +
> `ListingVerifier`/`ListingWireCodec`/`ListingTopic`/`ListingPublishService`,
> store `App\Plugins\DMarketGoods\Store\*` (`ListingIngestPipeline`/`ListingStore`/
> `MerchantSubscriptions`), listener `App\Listeners\ListingFeedIngestListener`,
> tabel `dmarket_listings` + `dmarket_merchant_follows`, CLI `listing:publish`/
> `listing:retire`/`listing:list`/`merchant:follow`. Hasil verifikasi memakai
> `App\Commerce\VerifyResult`. Skema di bawah = yang benar-benar dibangun,
> kecuali `stock_hint` yang ikut objek dan `listing_version` yang wajib ≥ 1.

Self-signed oleh **merchant key** penjual (§1). Content-addressed, append-only —
konsisten dengan `ProductDefinition`/`VendorOffer`, **kecuali** tak ada
`publisher_cert_id`:

```text
Listing {
  schema_version,
  network_id,
  object_type: "listing",
  listing_id,
  seller_signer_pubkey,                     // merchant key — identitas penjual
  seller_endpoint_id,                       // KLAIM alamat kontak, dibuktikan operasional
  title,
  description,
  category,
  price { amount, currency },
  shipping { regions: [...], cost_note },   // ongkir final dinego di order
  media: [ { blob_sha256, size, mime } ],   // foto: hash saja, byte via blob P2P
  stock_hint: "available" | "limited" | "out",
  status: "active" | "retired",
  listing_version,
  published_at,
  signature,                                 // oleh seller_signer_pubkey
}
```

Aturan:

- Verifikasi = signature cocok `seller_signer_pubkey`. **Tidak ada** rantai cert
  yang dicek — memang tak ada rantai. Listing valid berarti "peer ini benar-benar
  menerbitkan ini", bukan "isi listing ini benar".
- `media` hanya menyimpan hash; byte foto ditarik lewat blob P2P
  (`POST /blobs/pull`, kernel — sudah ada, dipakai juga jalur artifact di
  [`../50-license/40-package-delivery.md`](../50-license/40-package-delivery.md)).
  Byte yang hash-nya tak cocok DILARANG ditampilkan.
- Ubah harga/stok = `Listing` baru dengan `listing_version` naik. **Tak ada
  delete**; berhenti berjualan = `status: "retired"` yang ditandatangani.
- Harga di listing bersifat **indikatif**. Yang mengikat adalah angka di
  `Accepted` pada alur order ([`10-fulfillment-and-disputes.md`](10-fulfillment-and-disputes.md)),
  karena ongkir dan ketersediaan baru pasti di sana.

## 3. Feed per-penjual, bukan feed global

Katalog lisensi DLabs memakai satu feed global — jumlah produknya belasan dan
semua node memang perlu tahu semuanya. Marketplace **tidak boleh** menirunya:
tiap node akan menyimpan seluruh listing sedunia, dan biaya penyimpanan/gossip
tumbuh dengan jumlah listing global, bukan dengan minat pemakainya.

```text
topic penjual = sha256("dlabsos-dmarket-seller-v1:" || network_id || seller_endpoint_id)
```

- Kamu berlangganan feed penjual yang kamu **ikuti** atau yang **ditemukan lewat
  search** dan kamu simpan.
- Berhenti mengikuti = berhenti subscribe; objek lama boleh dibuang lokal (ini
  pembuangan cache, bukan delete domain — objeknya tetap ada di penerbitnya).
- Penemuan penjual baru lewat query fan-out, dijelaskan di
  [`../32-market-catalog-and-discovery.md`](../32-market-catalog-and-discovery.md).

## 4. Kendali spam ada di sisi PENERIMA

Karena listing gratis dan tanpa gerbang, penyaringan **tak mungkin** dilakukan
di titik terbit. Yang bisa dikendalikan hanya apa yang node-mu simpan dan
tampilkan:

- Objek dari penjual yang tak kamu ikuti tak pernah masuk store ini. Kalau ia
  datang sebagai **jawaban atas query-mu sendiri**, ia mendarat di tabel hasil
  pencarian yang fana & berkuota (M2, `dmarket_search_results`), dan baru pindah
  ke store saat kamu benar-benar mengikuti penjualnya — lihat koreksi 2 di
  [`../32-market-catalog-and-discovery.md`](../32-market-catalog-and-discovery.md).
- Hasil pencarian diurutkan dengan bobot trust graph
  ([`../38-reputation-and-trust-graph.md`](../38-reputation-and-trust-graph.md));
  penjual tak dikenal tetap muncul, tapi tak bisa menenggelamkan yang dikenal
  hanya dengan memasang 10.000 listing.
- Blokir per-`endpoint_id` bersifat lokal dan permanen sampai dicabut sendiri.
- Batas wajar per penjual per periode (jumlah listing, ukuran media) ditegakkan
  **saat ingest**, bukan saat tampil — objek yang melewati batas tak usah
  disimpan sama sekali.

## 5. Yang DILARANG

- Menyimpan listing dari peer yang tak dikenal tanpa permintaan eksplisit.
- Menampilkan listing yang signature-nya gagal (fail-closed, sama seperti
  katalog lisensi).
- Menampilkan foto dari byte yang hash-nya tak cocok `media[].blob_sha256`.
- Menampilkan penjual self-signed dengan penanda visual yang bisa dikira badge
  terverifikasi ([`20-verified-badge.md`](20-verified-badge.md)).
- Menaruh alamat, nomor telepon, atau identitas pembeli di dalam `Listing` —
  listing itu objek **publik yang menyebar**; PII hanya lewat mailbox.
