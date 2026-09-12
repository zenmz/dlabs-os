# MarketStore, Katalog, Offer, dan Bootstrap Discovery

> Bagian dari klaster [`README.md`](README.md). Dokumen ini mendefinisikan
> discovery data publik signed; order privat ada di
> [`35-order-protocol.md`](35-order-protocol.md).
>
> **STATUS (2026-07-30): TERIMPLEMENTASI (slice 6A)** — `ProductDefinition`/
> `VendorOffer`/`CatalogVerifier`/`MarketStore`/`CatalogIngestPipeline` di
> `plugins/DMarket/Catalog/`; publish via `packages/.../Catalog/CatalogPublishService`
> + CLI `catalog:publish-product`/`catalog:publish-offer`; `OrderService::submit`
> meresolve offer terverifikasi (offer tak lagi sintetis). Detail status +
> BLOCKER tersisa (endpoint-key signature `SignerEndpointBinding`, uji 2-host
> ditunda) di [`docs/00-reference/60-licensing.md`](../../00-reference/60-licensing.md)
> bagian "Yang belum ada".

## Kenapa bukan raw DocStore

Raw `DocStore` generik tidak cocok untuk katalog authoritative karena
unrestricted delete/persist-before-validation. Katalog memakai validated
`MarketStore` content-addressed dengan signed retirement/supersession, bukan
tombstone.

## Signed Product Catalog

Product definition authoritative diterbitkan operational admin:

```text
ProductDefinition {
  product_id: "dlabsos-core" | "plugin:{slug}" | "widget:{slug}",
  display_name,
  description,
  available_kinds,
  allowed_terms_days,
  compatibility: { min_kernel, max_kernel | null },
  terms_version,
  terms_hash,
  status: "active" | "retired",
  catalog_version,
  published_at,
  publisher_cert_id,
  signature,
}
```

Topic:

```text
sha256("dlabsos-dmarket-catalog-v1:" || network_id)
```

Content-addressed `MarketStore` objects:

```text
product:{product_id}:{catalog_version} = signed definition
offer:{offer_hash}                     = signed vendor offer
```

Masuknya object diverifikasi sebelum persist. Product/offer tidak dihapus;
retire/expire/supersede adalah signed object/state baru.

Product yang `retired` tidak boleh dijual baru, tetapi lisensi lifetime lama
tetap dapat diverifikasi.

### Resolusi cert untuk verifikasi pra-pembelian

`ProductDefinition` dan `VendorOffer` hanya menunjuk `publisher_cert_id` /
`seller_cert_id` / `signer_endpoint_binding_hash`, bukan menyertakan cert-nya.
Cert operasional, `ResellerCert`, `SignerEndpointBinding`, dan governance event
yang dibutuhkan untuk memverifikasi katalog/offer adalah **objek publik** yang
direplikasi lewat LicenseStore/governance forest
(§[`22`](50-license/10-replication-and-verification.md), key `cert:{cert_hash}` dan
`authority:{event_hash}`) — **bukan** rahasia dan **bukan** data privat buyer.
Karena itu buyer yang sudah catch-up kedua topic (catalog + license forest) dapat
memverifikasi rantai offer→cert→RootPolicy **sebelum** mengirim order atau
menerima LicenseBundle apa pun. Offer yang cert/binding-nya belum tiba
di-quarantine (ditandai "belum terverifikasi"), bukan ditampilkan sebagai valid.

## Bootstrap dan discovery instalasi baru

Desentralisasi tidak menghapus kebutuhan **first peer**. Instalasi baru belum
punya kontak, sehingga tidak dapat memperoleh katalog/ledger hanya dari topic
hash. Default v1:

```text
BootstrapDirectory {
  network_id,
  version,
  endpoints: [{endpoint_id, encryption_pubkey, role_hint}],
  valid_until,
  publisher_cert_id,
  signature,
}
```

- build membawa last-known signed directory berisi minimal 3 endpoint biasa
  (admin + bootstrap reseller/peer) di operator/lokasi berbeda;
- directory baru disebarkan lewat MarketStore dan hanya diterima bila
  operational-signed + version lebih tinggi;
- bootstrap peer **bukan trust authority**; ia hanya memberi jalur awal ke
  katalog/inventory LicenseStore;
- jika semua bootstrap offline, buyer dapat import vendor invite:

```text
dmarket://invite/<base64url(offer + SignerEndpointBinding)>
```

- existing license tetap verify offline meski semua bootstrap hilang;
- browse/update/revoke catch-up menunggu minimal satu peer reachable.

Reseller boleh opt-in jadi bootstrap peer, tetapi tak mendapat capability
kriptografis tambahan.

## VendorOffer

Admin/reseller mempublikasikan offer:

```text
VendorOffer {
  offer_id,
  seller_signer_pubkey,
  seller_cert_id,
  signer_endpoint_binding_hash,
  seller_endpoint_id,
  seller_encryption_pubkey,
  product_id,
  kind,
  term_days | null,
  currency: "IDR",
  amount_minor: u64,
  valid_from,
  valid_until,
  note,
  signature,
}
```

Verifier katalog memastikan cert seller masih valid, endpoint binding
dual-signed valid, scope produk/kind/term sesuai, dan offer belum expired.
**Harga bukan bagian LicenseCert**; offer hash masuk order untuk bukti apa yang
dipilih buyer.

Payment instruction (nomor rekening/QR/personal data) **tidak wajib dibroadcast**.
Ia dikirim privat dalam `OrderAccepted` atau ditampilkan dari contact profile
yang memang dibagikan seller.

---

# Dua model distribusi katalog (2026-08-06)

Seluruh bagian di atas menjelaskan **model feed global** — dan itu tetap benar
untuk vertikal lisensi. Sejak DMarket jadi ekosistem yang juga menampung barang
fisik ([`02-ecosystem-concept.md`](02-ecosystem-concept.md)), model itu tidak
lagi cukup, dan **tidak boleh** ditiru begitu saja oleh marketplace.

| | Vertikal lisensi | Vertikal marketplace |
|---|---|---|
| Distribusi | **Satu feed global** `sha256("dlabsos-dmarket-catalog-v1:"‖network_id)` | **Satu feed per penjual** `sha256("dlabsos-dmarket-seller-v1:"‖network_id‖seller_endpoint_id)` |
| Siapa berlangganan | Semua node | Hanya yang mengikuti penjual itu |
| Penemuan | Bootstrap directory + katalog ikut tersebar sendiri | **Query fan-out** ke peer tersambung |
| Otoritas objek | `publisher_cert_id` root-signed | Self-signed identitas penjual |

## Kenapa feed global tak dipakai marketplace

Katalog lisensi berisi belasan produk dan semua node memang perlu tahu
semuanya — biayanya konstan dan kecil. Marketplace tidak begitu: dengan satu
feed global, **tiap node menyimpan dan menggosipkan seluruh listing sedunia**,
sehingga biaya penyimpanan/bandwidth tumbuh mengikuti jumlah listing global,
bukan mengikuti minat pemakainya. Ditambah listing gratis dibuat, satu penerbit
agresif bisa membebani seluruh jaringan. Karena itu marketplace memakai feed
per-penjual: yang kamu simpan adalah yang kamu pilih untuk diikuti.

## Search fan-out — menemukan penjual yang belum diikuti

```text
buyer ──query(kata kunci, kategori)──► peer tersambung (bounded)
                                        │
       ◄──jawaban: Listing signed ──────┘  (kuota per jawaban)
                                        │
                                        └─► peer meneruskan ke kontaknya
                                            (TTL kecil, mis. 2 hop)
```

> **STATUS: TERIMPLEMENTASI (M2, 2026-08-07)** — `App\Plugins\DMarketGoods\Search\*`
> (`SearchService`/`SearchQuery`/`SearchAnswer`/`SearchWireCodec`/`SearchTopic`/
> `SearchLimits`/`ListingMatcher`/`SearchRanker`), tabel `dmarket_search_queries` +
> `dmarket_search_results`, listener `App\Listeners\ListingSearchMailboxListener`,
> CLI `listing:search`/`listing:search:results`. Tiga koreksi terhadap gambar di
> bawah dicatat di sub-bagian berikutnya.

Bahan kernel yang di-reuse — **tak ada yang perlu dibangun dari nol**:

- **Direktori presence** untuk menemukan kandidat node (hanya menandakan node
  pernah heartbeat, bukan bukti koneksi — lihat
  [`../45-p2p-global-directory-sync.md`](../45-p2p-global-directory-sync.md) §1).
- **`online_peers` kernel** untuk tahu siapa yang benar-benar tersambung; peer
  online **didahulukan** saat memilih sasaran query (lihat koreksi 3).
- **Mailbox terenkripsi** sebagai pembawa query & jawaban (standar kernel yang
  sudah dipakai order/LicenseBundle).
- **Blob P2P** untuk menarik byte foto listing sesuai hash.

Aturan yang mengikat implementasi:

- Query WAJIB ber-TTL kecil dan ber-fanout terbatas; tanpa itu satu pencarian
  membanjiri jaringan (amplification).
- Jawaban yang tak diminta DILARANG disimpan — hanya jawaban atas query yang
  benar-benar dikeluarkan/dilewati node ini, dalam jendela waktunya, dan berkuota
  (lihat koreksi 2 soal ke mana ia disimpan).
- Hasil diurutkan berbobot trust graph
  ([`38-reputation-and-trust-graph.md`](38-reputation-and-trust-graph.md)),
  bukan murni relevansi teks — kalau tidak, peringkat dikuasai pembuat listing
  terbanyak.
- Kata kunci query adalah metadata yang bocor ke peer yang dilewatinya. UI
  DILARANG menjanjikan pencarian privat.
- Hasil pencarian **tidak pernah lengkap** dan WAJIB ditampilkan seperti itu —
  bukan sebagai daftar seluruh penawaran yang ada
  ([`02-ecosystem-concept.md`](02-ecosystem-concept.md) §5).

Objek listing & aturan penjualnya: [`52-marketplace/00-listing-and-seller.md`](52-marketplace/00-listing-and-seller.md).

## Tiga koreksi dari implementasi M2 (2026-08-07)

**1. Jawaban pulang lewat jalur yang sama (reverse-path), bukan langsung.** Diagram
di atas menyiratkan peer 2-hop menjawab langsung ke peminta. Itu tak bisa dilakukan:
`send_mailbox` kernel (`daemons/p2p/src/mailbox.rs`) menolak kirim ke endpoint yang
tak punya `enc_pubkey` di store kontak, dan peer jauh belum tentu mengenal peminta.
Jadi A→B→C, C menjawab ke B, B meneruskan jawaban itu ke A:

```text
A ──query(ttl 2)──► B ──query(ttl 1, reply_to=B)──► C
A ◄──jawaban(hop 1)── B ◄──jawaban(hop 0)────────── C
```

Yang harus disadari: **perelay bisa menyembunyikan atau menyelipkan hasil**. Yang tak
bisa ia lakukan adalah mengarang isinya — tiap `Listing` self-signed dan diverifikasi
ulang di **setiap** hop, bukan cuma di ujung. Efek samping yang menguntungkan:
endpoint peminta tak pernah terbuka ke peer jauh.

**2. Hasil pencarian TIDAK masuk store listing.** Kalimat "objek dari peer tak dikenal
masuk store kalau ia jawaban atas query node ini" dikoreksi: hasil mendarat di tabel
fana `dmarket_search_results`, terpisah dari `dmarket_listings`. Store listing berarti
"penjual yang kupilih untuk kuikuti", dan gerbang itulah satu-satunya kendali banjir
milik penerima ([`52-marketplace/00-listing-and-seller.md`](52-marketplace/00-listing-and-seller.md) §4);
kalau tiap pencarian ikut mengisinya, gerbangnya masih ada tapi tak lagi berarti.
Perpindahan terjadi saat `merchant:follow`, dan tetap lewat pipeline ingest M1 yang
sama — tak ada jalur masuk kedua ke store.

**3. `online_peers` jadi prioritas, bukan syarat.** Rancangan awal menyaring sasaran
query ketat ke `online_peers`. Uji jalur nyata menunjukkan nilai itu berasal dari
keanggotaan topic gossip: node yang belum berlangganan feed siapa pun membacanya
kosong, sehingga pencarian berubah jadi **no-op senyap** padahal peer-nya terjangkau
lewat mailbox. Sekarang sasaran = kontak dikenal, diurutkan online dulu lalu
tepercaya, dipotong di `MAX_FANOUT`. Peer yang ternyata mati tak merugikan: jawabannya
sekadar tak datang, dan jawaban telat lewat relay mailbox tetap ditolak gerbang
jendela query.
