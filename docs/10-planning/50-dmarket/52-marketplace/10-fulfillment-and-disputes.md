# Pemenuhan Pesanan Barang Fisik & Sengketa

> Bagian dari [`README.md`](README.md). Transport & state machine dipakai ulang dari
> [`../35-order-protocol.md`](../35-order-protocol.md) — dokumen ini hanya
> mendefinisikan yang **berbeda** untuk barang fisik.
>
> **STATUS: TERIMPLEMENTASI (M3, 2026-08-07)** — `App\Plugins\DMarketGoods\Order\*`
> (`MarketplaceOrderService`, `ListingOrderRequest`/`ListingOrderAccepted`/
> `Shipment`/`DeliveryConfirmation`/`DisputeNote`, `ShippingContact`/`ContactStore`/
> `ContactRetention`), tabel `dmarket_order_contacts` + kolom
> `dmarket_orders.counterparty_endpoint_id`/`fulfillment_json`, CLI
> `market:order:*`.
>
> **Temuan survei yang memperbesar scope M3.** Kalimat "wire object dasar dipakai
> ulang" di atas ternyata tak bisa dipenuhi untuk pesan pertama: `OrderRequest`
> bersama me-resolve `offer_id` ke `VendorOffer` di katalog lisensi, sehingga order
> marketplace **tak punya jalan masuk sama sekali** — satu-satunya cara membuatnya
> adalah memalsukan `VendorOffer` (persis yang dilakukan fixture M0). Jadi M3 juga
> membuka jalur order dari `Listing`; detailnya di §7.

## 1. State machine

Vertikal lisensi berakhir saat lisensi diterbitkan. Barang fisik punya dua
langkah lagi setelah pembayaran, dan ujungnya bukan objek yang menggerbangi
apa pun — melainkan **bukti serah-terima**:

```text
Request ──► Accepted ──► PaymentReported ──► Shipped ──┬──► Received
                                                        └──► Disputed
       ╰──► Cancelled (dari state mana pun sebelum Shipped)
```

| State | Ditandatangani | Isi penting |
|---|---|---|
| `Request` | pembeli | listing_id + listing_version, jumlah, wilayah kirim (kasar) |
| `Accepted` | penjual | **harga final + ongkir final**, instruksi bayar, masa berlaku penawaran |
| `PaymentReported` | pembeli | klaim sudah bayar + referensi bukti (privat) |
| `Shipped` | penjual | kurir + nomor resi (opsional), perkiraan tiba |
| `Received` | pembeli | konfirmasi barang diterima |
| `Disputed` | pembeli **atau** penjual | kode alasan; tak membatalkan apa pun |

Aturan transisi:

- `Accepted` yang lewat masa berlaku tidak otomatis batal secara global — ia
  hanya berhenti bisa dilanjutkan di sisi yang jam-nya sudah lewat. Tidak ada
  waktu tepercaya di jaringan ini (invariant klaster).
- `Received` WAJIB berasal dari pembeli. Penjual DILARANG bisa menyatakan
  barangnya sudah diterima.
- `Disputed` boleh terjadi setelah `Shipped` **maupun** setelah `Received`
  (barang datang tapi tidak sesuai).
- Semua transisi idempoten atas `order_id` — pesan mailbox at-least-once, pola
  sama `OrderService` vertikal lisensi.

## 2. Yang ditandatangani di ujung

Saat `Received` (atau saat sengketa ditutup kedua pihak), masing-masing pihak
menerbitkan `TradeReceipt` — objek reputasi, bukan objek order. Definisi &
aturan bobotnya ada di
[`../38-reputation-and-trust-graph.md`](../38-reputation-and-trust-graph.md).

**Tidak ada** `IssuerEvent`, tidak ada `LicenseBundle`, tidak ada entitlement.
Kode yang menganggap semua order berakhir di penerbitan lisensi (hari ini:
`OrderService::approve()`) harus dipecah per vertikal sebelum jalur ini dibangun.

## 3. PII — bagian paling sensitif vertikal ini

Barang fisik butuh **alamat**. Ini data pribadi paling berbahaya yang pernah
masuk sistem ini, jadi aturannya keras:

- Alamat, nama penerima, dan nomor telepon dikirim **hanya** lewat mailbox
  terenkripsi ke lawan transaksi, **hanya** setelah `Accepted`, dan **tidak
  pernah** masuk feed/broadcast apa pun. Ini perluasan langsung invariant
  privasi pembayaran yang sudah terbukti di vertikal lisensi (§6
  [`../05-design-invariants.md`](../05-design-invariants.md)).
- Nomor resi juga PII lunak (bisa dipakai melacak) — perlakuan sama.
- Objek order publik (kalau ada) hanya boleh memuat commitment/hash, tak pernah
  isi alamat.
- Penjual DILARANG mem-publish ulang alamat pembeli dalam bentuk apa pun. Sistem
  tak bisa mencegahnya secara teknis, tapi UI DILARANG menyediakan jalannya
  (tak ada tombol "bagikan detail pesanan").
- Retensi: alamat disimpan lokal selama pesanan berjalan + masa sengketa wajar,
  lalu ditawarkan untuk dihapus. Jangan simpan selamanya "untuk riwayat".

Cara ini diwujudkan (M3): alamat hidup **hanya** di tabel `dmarket_order_contacts`,
tak pernah di objek bertanda tangan mana pun; yang beredar cuma `contact_hash`.
Pengirimannya adalah **aksi eksplisit pembeli** (`market:order:contact`), bukan
otomatis saat `Accepted` tiba — kalau otomatis, pengungkapan data pribadi jadi
dipicu aksi PENJUAL, dan pembeli tak sempat mundur setelah melihat harga finalnya.
Kontak yang datang sebelum `Accepted` tak disimpan sama sekali. Purge menghapus
isinya dan menyisakan hash, jadi sengketa lama tetap bisa dibuktikan tanpa alamat
siapa pun masih tersimpan.

## 4. Sengketa: dicatat, bukan diputus

Sistem **tidak** menahan dana (tak ada dana yang lewat), **tidak** membatalkan,
dan **tidak** memutus siapa yang benar. Yang bisa dilakukan:

1. Salah satu pihak menerbitkan `Disputed` bertanda tangan dengan kode alasan
   (`tidak-sampai`, `tidak-sesuai`, `rusak`, `lainnya`).
2. Lawan transaksi boleh menerbitkan tanggapan bertanda tangan.
3. Kalau keduanya sepakat selesai, masing-masing menerbitkan `TradeReceipt`
   dengan `outcome` yang disepakati.
4. Kalau tidak sepakat, sengketa **tetap terbuka selamanya** — dan itu sendiri
   adalah sinyal reputasi. Tak ada tombol "menangkan saya".

UI WAJIB menjelaskan ini sebelum pembeli membayar, bukan setelah bermasalah.
DLabs tidak menengahi ([`../02-ecosystem-concept.md`](../02-ecosystem-concept.md) §4).

## 5. Pembayaran

Sama seperti vertikal lisensi: **100% manual di luar sistem**, instruksi bayar
dikirim privat lewat mailbox, tak pernah masuk broadcast. Tak ada gateway, tak
ada escrow, tak ada penahanan dana.

Risiko yang tak bisa dihilangkan dan WAJIB dinyatakan di UI: **pihak yang
membayar lebih dulu menanggung risiko penuh.** Reputasi menaikkan biaya
penipuan, tidak menghapusnya.

## 6. Pertanyaan terbuka — dijawab saat implementasi (2026-08-07)

- **Boleh `Shipped` tanpa resi.** `Shipment.carrier`/`tracking_ref` opsional.
  Mewajibkan resi akan mengecualikan antar-sendiri dan COD, justru transaksi
  lingkaran-kenal yang paling cocok untuk marketplace ini.
- **Pembatalan sepihak penjual setelah `PaymentReported` = `Disputed`**, tanpa
  status `RefundClaimed` baru. Status tambahan hanya akan menyiratkan sistem
  mengurus pengembalian dana — padahal tak ada dana yang lewat sini dan tak ada
  yang bisa dipaksa mengembalikannya.
- **Masa retensi PII = 90 hari** sejak pesanan mencapai ujungnya
  (`ContactRetention::WINDOW_SECS`). Cukup panjang untuk sengketa yang muncul
  belakangan, cukup pendek untuk bukan arsip. Purge **manual**
  (`market:order:purge-contact`) — repo ini belum punya pola scheduler untuk hal
  semacam ini, dan penghapusan data lebih baik dijalankan sadar.

## 7. Bentuk yang dibangun (M3)

**Wire object sendiri, bukan menumpang objek lisensi.** `OrderRequest` bersama
membawa `offer_hash`, `requested_kind`, `requested_term_days`, `accepted_terms_hash`,
dan `signer_endpoint_binding_hash` — lima field yang tak satu pun berarti untuk sapu.
Menumpanginya berarti mengisi field dengan kebohongan sopan, dan kebohongan itu ikut
ditandatangani. Karena itu:

| Objek | Penerbit | Catatan |
|---|---|---|
| `ListingOrderRequest` | pembeli | `listing_content_hash` mengunci persis versi listing yang dilihat pembeli |
| `ListingOrderAccepted` | penjual | `item_minor` & `shipping_minor` **terpisah** — ongkir paling sering diperselisihkan, dan total gabungan membuatnya tak bisa dibuktikan |
| `PaymentReported` | pembeli | dipakai **apa adanya** dari protokol bersama (isinya memang netral vertikal) |
| `Shipment` | penjual | resi opsional; membawa `contact_hash`, bukan alamat |
| `DeliveryConfirmation` | pembeli | ditegakkan lewat `OrderRecords::require(..., 'buyer')` |
| `DisputeNote` | keduanya | `kind: open\|response`, hanya `note_hash` — teksnya lewat mailbox |

Yang **dipakai bersama** tetap bersama: `OrderMessenger` (gerbang kontak dikenal),
`OrderRecords`, tabel `dmarket_orders`, `OrderStatus`, dan `OrderStateMachine` —
cabang `marketplace`-nya yang M0 sengaja kosongkan kini terisi
(`payment_reported→shipped`, `shipped→received|disputed`, `received→disputed`, dan
`disputed` **buntu**).

Satu perbaikan yang dipaksa M3 di kernel bersama: `reportPayment()`/`cancel()`/
`reject()` dulu menggali lawan transaksi dengan `OrderRequest::fromArray(request_json)`
— diam-diam mengasumsikan semua order berbentuk objek vertikal lisensi. Sekarang ada
kolom `dmarket_orders.counterparty_endpoint_id`
([`../35-order-protocol.md`](../35-order-protocol.md)).
