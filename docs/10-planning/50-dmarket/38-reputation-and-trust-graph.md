# Reputasi & Trust Graph — Pengganti Escrow di Jaringan Tanpa Perantara

> Bagian dari klaster [`README.md`](README.md). Dokumen **kernel commerce**:
> dipakai vertikal marketplace, dan boleh dipakai vertikal lisensi untuk menilai
> reseller — tapi lisensi tidak bergantung padanya (di sana jaminan datang dari
> rantai cert, lihat [`10-trust-chain.md`](10-trust-chain.md)).
>
> **Status: TERIMPLEMENTASI (M4, 2026-08-07).** `App\Plugins\DMarketGoods\Reputation\*`
> (`TradeReceipt`, `TradeReceiptVerifier`, `ReputationService`, `ReputationScorer`,
> `ReputationScore`, `ReputationLimits`, `ReputationWireCodec`, `ReputationTopic`) +
> `Store\ReputationStore`/`ReputationIngestPipeline` + tabel
> `dmarket_trade_receipts` + CLI `market:receipt:*`/`market:reputation`. Ditulis
> 2026-08-06 bersama keputusan DMarket jadi ekosistem P2P
> ([`02-ecosystem-concept.md`](02-ecosystem-concept.md)).
>
> **Koreksi penting yang lahir dari uji sybil (§4).** Bobot kecil **per-penyaksi**
> saja TIDAK cukup: 1.000 identitas × 0,05 menghasilkan bobot 50, dua puluh kali
> lipat satu kontak tepercaya — persis serangan yang mau dicegah, dan kriteria exit
> dokumen ini gagal saat pertama diuji. Yang bekerja adalah membatasi sumbangan
> **TOTAL seluruh orang asing** (`ReputationLimits::STRANGER_TOTAL_CAP`, kini
> setengah suara satu kontak tepercaya, berapa pun jumlah mereka).

## 1. Masalah yang diselesaikan

Marketplace terpusat sebenarnya menjual dua hal yang jarang disebut: **escrow**
(uang ditahan sampai barang diterima) dan **arbitrase** (ada yang memutus saat
sengketa). Begitu perantaranya dibuang, dua-duanya ikut hilang.

Kriptografi tidak bisa menggantikannya. Signature membuktikan **siapa berjanji
apa**; ia tidak bisa membuktikan sapunya benar-benar dikirim. Jadi yang bisa
dibangun bukan jaminan, melainkan **biaya reputasi bagi yang ingkar** — dan itu
hanya bekerja kalau kesaksian tak bisa dipalsukan dan tak bisa diborong.

## 2. `TradeReceipt` — kesaksian ditandatangani dua pihak

Objek signed content-addressed, pola sama katalog
([`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md)):

```text
TradeReceipt {
  schema_version,
  network_id,
  object_type: "trade-receipt",
  receipt_id,
  order_ref_hash,          // ikat ke order tanpa membocorkan isinya
  counterparty_endpoint_id,
  role: "buyer" | "seller",
  outcome: "completed" | "disputed" | "cancelled",
  rating: 1..5 | null,
  note_hash: sha256 | null,  // catatan bebas TIDAK disebar, hanya hash-nya
  completed_at,
  signature_by_self,
  signature_by_counterparty | null,
}
```

Aturan yang menentukan bobotnya:

- Receipt dengan **dua** signature = kedua pihak mengakui transaksi terjadi.
  Hanya ini yang dihitung penuh.
- Receipt **satu** signature (`signature_by_counterparty: null`) = klaim
  sepihak. Disimpan, ditampilkan sebagai klaim, **bobot ~0** dalam skor.
- `order_ref_hash` WAJIB merujuk order nyata di jalur
  [`35-order-protocol.md`](35-order-protocol.md). Tanpa itu, dua identitas
  bersekongkol bisa mencetak receipt tanpa pernah bertransaksi — dengan itu,
  mereka setidaknya harus menjalani alur order lengkap.
- Isi catatan/ulasan tekstual DILARANG disebar di feed publik; yang disebar
  hanya hash-nya, teks dikirim ke lawan transaksi lewat mailbox. Ini menjaga
  invariant privasi klaster (§6 [`05-design-invariants.md`](05-design-invariants.md))
  sekaligus mencegah feed jadi kanal penyebaran konten sembarang.

## 3. Skor dihitung LOKAL, tidak pernah global

**Keputusan: tidak ada skor reputasi otoritatif.** Tiap node menghitung
skornya sendiri dari kesaksian yang ia punya, dibobot menurut **jarak sosial**
penyaksi terhadap dirinya.

```text
skor(penjual) = Σ bobot(penyaksi) × nilai(receipt)
bobot(penyaksi) = f(jarak trust graph dari SAYA ke penyaksi)
  jarak 1 (kontak tepercaya saya)        → bobot penuh
  jarak 2 (tepercaya oleh kontak saya)   → bobot turun tajam
  jarak ≥3 atau tak terhubung            → ~0
```

Kenapa lokal: skor global butuh satu pihak yang menghitung dan menyatakannya —
itu server pusat, persis yang dihindari. Skor global juga jadi target manipulasi
tunggal. Konsekuensinya jujur: **dua orang bisa melihat angka berbeda untuk
penjual yang sama**, dan UI WAJIB menampilkannya sebagai "menurut jaringanmu",
bukan sebagai fakta.

Bahan trust graph sudah ada di kernel dan **tidak perlu dibangun ulang**:
kontak tepercaya + QR trust-binding nonce challenge-response + CA komunitas —
lihat [`../../00-reference/50-workspace/70-p2p/20-contacts-directory.md`](../../00-reference/50-workspace/70-p2p/20-contacts-directory.md).

## 4. Anti-sybil

Identitas P2P gratis dibuat, jadi pertahanan tidak boleh bertumpu pada
"satu identitas satu suara".

- Kesaksian dari identitas yang **tak terhubung ke trust graph-mu** berbobot ~0.
  Membuat 1.000 identitas palsu tidak menaikkan skor di mata siapa pun yang
  penting, karena tak satu pun dari mereka terhubung ke kontak tepercaya korban.

  > **Cara ini benar-benar ditegakkan (M4).** Bobot kecil per-penyaksi tak cukup —
  > 0,05 × 1.000 tetap mengalahkan satu kontak tepercaya. Yang bekerja adalah
  > **plafon total**: seluruh orang asing bersama-sama tak pernah melebihi
  > `STRANGER_TOTAL_CAP` (default 0,5 = setengah suara satu kontak tepercaya),
  > berapa pun jumlah identitasnya. Diuji langsung dengan 1.000 identitas kolusi.
- Receipt WAJIB berpasangan dengan order nyata → serangan butuh ongkos alur
  transaksi penuh, bukan sekadar `INSERT`.
- Verified badge ([`52-marketplace/20-verified-badge.md`](52-marketplace/20-verified-badge.md))
  memberi jalur kedua yang **berbiaya uang**, bukan berbiaya komputasi.

## 5. Penyalahgunaan yang harus dinyatakan terbuka

Sistem reputasi selalu punya sisi gelap. Dinyatakan di sini supaya tidak
ditemukan lagi sebagai "bug" nanti:

| Serangan | Efek | Peredam (bukan solusi) |
|---|---|---|
| Kolusi cincin | Sekelompok akun saling memberi receipt bagus | Bobot jarak sosial: cincin yang tak tersambung ke graf korban tak berpengaruh |
| Pemerasan lewat ulasan | Pembeli mengancam `disputed` untuk menekan penjual | Receipt sepihak berbobot ~0; `disputed` butuh jejak order |
| Serangan bakar-reputasi | Kompetitor memborong transaksi kecil lalu men-*dispute* | Bobot per-penyaksi dibatasi, receipt berulang dari satu lawan transaksi jenuh |
| Cold start | Penjual baru selamanya sulit mulai | Badge berbayar & jaminan kontak langsung sebagai jalur masuk alternatif |
| Reputasi dijual | Akun bereputasi baik dipindahtangankan | Tak terdeteksi sistem — risiko diterima, sama seperti marketplace mana pun |

## 6. Batas — WAJIB dinyatakan di UI

- Reputasi **bukan jaminan**. Pihak yang membayar lebih dulu tetap menanggung
  risiko penuh.
- Skor tinggi hanya berarti "banyak kesaksian baik dari orang yang jaringanmu
  percaya", bukan "aman".
- Ketiadaan skor (penjual baru) **bukan** tanda buruk, dan UI DILARANG
  menampilkannya seperti peringatan bahaya.
- Sistem tidak membatalkan, tidak menahan dana, dan tidak memutus sengketa —
  lihat [`52-marketplace/10-fulfillment-and-disputes.md`](52-marketplace/10-fulfillment-and-disputes.md).

## 7. Pertanyaan terbuka — sebagian dijawab (M4, 2026-08-07)

- **Penyebaran receipt: KEDUANYA.** Penyaksi menerbitkan ke feed-nya sendiri
  (supaya pihak yang dinilai tak jadi kurator penilaian atas dirinya), dan pihak
  yang dinilai menerbitkan versi ber-dua-tanda-tangan ke feed-nya (supaya
  penemuannya mudah). Objeknya content-addressed, jadi node yang mengikuti keduanya
  tetap melihat satu. Tak ada topic baru: feed per-penjual M1 dipakai apa adanya
  lewat amplop ber-`kind`.
- **Bobot & saturasi** sudah punya angka default v1 di `ReputationLimits` (tepercaya
  1,0 · kontak 0,5 · penjual yang diikuti 0,5 · orang asing 0,05 dengan plafon total
  0,5 · saturasi 0,25× sesudah kesaksian ke-3 dari penyaksi yang sama). Tetap
  **default**, bukan invariant — silakan diubah begitu ada data jaringan nyata.
- **Masih terbuka:** kadaluarsa receipt (apakah transaksi 3 tahun lalu dihitung
  penuh) — sengaja belum dikunci, butuh pemakai dulu.

## 8. Batas yang diterima terbuka: pihak yang dinilai bisa menolak

Karena bobot penuh menuntut dua tanda tangan, penjual **bisa menolak** ikut
menandatangani kesaksian buruk. Sistem tak bisa memaksanya, dan tak berpura-pura
bisa: konsekuensinya jujur — **reputasi buruk sulit terbentuk**, dan yang beredar
berbobot penuh cenderung kesaksian yang mau diakui kedua pihak.

Yang dilakukan implementasi cuma satu, dan itu memang batasnya: **tidak
menyembunyikan penolakan**. Receipt sepihak tetap tersimpan & ditampilkan sebagai
klaim, dan setelah `COUNTERSIGN_GRACE_SECS` (default 14 hari) ia terbaca
"menggantung tanpa ditanggapi". Skor siapa pun **tidak** turun karenanya — menurunkan
skor lewat klaim sepihak akan membuka pintu fitnah yang jauh lebih murah daripada
masalah yang ditutupnya.
