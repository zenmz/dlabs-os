# Verified Badge Penjual (Berbayar)

> Bagian dari [`README.md`](README.md). Ini titik temu dua vertikal: badge dijual
> lewat jalur order & cert **yang sudah jalan** di
> [`../50-license/README.md`](../50-license/README.md).

## 1. Kenapa ada

Marketplace ini permissionless — siapa saja boleh jualan tanpa mendaftar
([`00-listing-and-seller.md`](00-listing-and-seller.md)). Akibatnya penjual
sungguhan tak punya cara membedakan diri dari akun sekali-pakai, dan pembeli
tak punya jalur kepercayaan selain reputasi yang butuh waktu terbentuk
(masalah cold start, [`../38-reputation-and-trust-graph.md`](../38-reputation-and-trust-graph.md) §5).

Badge menutup celah itu dengan sinyal yang **berbiaya uang, bukan berbiaya
komputasi** — sekaligus jadi sumber pendapatan DLabs kedua setelah lisensi
produk ([`../02-ecosystem-concept.md`](../02-ecosystem-concept.md) §3).

## 2. Mekanismenya: nol mekanisme baru

Badge adalah **cert bermasa-berlaku** yang ditandatangani DLabs, diterbitkan
lewat ceremony yang sama dengan cert lain di klaster ini:

```text
SellerBadgeCert {
  schema_version,
  network_id,
  object_type: "seller-badge",
  cert_id,
  holder_endpoint_id,        // endpoint penjual — bukan pubkey baru
  tier,                      // v1: satu tier saja
  not_before, not_after,     // WAJIB berbatas waktu
  root_epoch,
  root_signatures,           // threshold, sama seperti cert lain
}
```

Alur pembeliannya **memakai vertikal lisensi apa adanya**:

1. Penjual mengajukan order untuk produk `dmarket-verified-seller` lewat order
   protocol yang sudah ada ([`../35-order-protocol.md`](../35-order-protocol.md)).
2. Pembayaran manual + approve manual, sama seperti pembelian lisensi.
3. DLabs menjalankan pemeriksaan identitas di luar sistem (lihat §3), lalu
   menerbitkan cert lewat `CertIssuanceCeremony` yang sudah dipakai cert
   operational/reseller/release.
4. Cert menyebar lewat feed governance yang sudah ada; node lain memverifikasinya
   dengan `CertResolver` + `ChainVerifier` — **tanpa kode verifikasi baru**,
   hanya tipe cert baru yang dikenali.

Perpanjangan = cert baru. Pencabutan = event revocation lewat jalur revocation
yang sudah ada; node yang sudah menerima revocation WAJIB berhenti menampilkan
badge.

## 3. Apa yang badge NYATAKAN — dan apa yang TIDAK

Ini bagian yang paling berbahaya kalau salah dikomunikasikan, karena badge
berbayar mudah dibaca pembeli sebagai jaminan.

**Badge menyatakan:** DLabs pernah memeriksa identitas pemegang endpoint ini
sampai tingkat yang dinyatakan tier-nya, pada waktu penerbitan, dan cert-nya
belum kadaluarsa/dicabut.

**Badge TIDAK menyatakan:**

- bahwa barangnya ada, asli, legal, atau akan dikirim;
- bahwa penjualnya jujur atau akan tetap jujur;
- bahwa ada uang kembali, penjaminan, atau penengahan bila bermasalah;
- bahwa DLabs merekomendasikan penjual ini.

Aturan tampilan yang WAJIB ditegakkan implementasi:

- Label badge menyebut **identitas terverifikasi**, bukan kata "terpercaya",
  "aman", "resmi", atau "terjamin".
- Penjelasan "apa artinya ini" WAJIB dapat dibuka satu ketukan dari badge, dan
  memuat daftar "TIDAK menyatakan" di atas.
- Badge DILARANG ikut menaikkan skor reputasi secara diam-diam. Ia sinyal
  terpisah yang ditampilkan berdampingan, bukan dicampur ke angka.
- Penanda visual penjual self-signed DILARANG menyerupai badge.

## 4. Konsekuensi yang diterima

- **DLabs menjadi pihak yang memeriksa identitas sebagian penjual.** Itu peran
  nyata dengan tanggung jawab nyata: proses pemeriksaan, penyimpanan dokumen,
  dan kebijakan pencabutan harus tertulis sebelum badge pertama dijual — lihat
  [`../55-policy-and-operations.md`](../55-policy-and-operations.md).
- Data identitas yang diperiksa **tidak boleh** masuk ke jaringan P2P dalam
  bentuk apa pun. Yang menyebar hanya cert-nya; dokumen tetap di luar sistem.
- Badge berbayar bisa dibaca sebagai "membeli kepercayaan". Peredamnya: harga
  wajar, masa berlaku pendek, pencabutan yang benar-benar dijalankan saat ada
  penipuan terbukti, dan bahasa UI yang tidak melebih-lebihkan.

## 5. Pertanyaan terbuka

- Tingkat pemeriksaan v1: cukup verifikasi kontak & identitas dasar, atau
  perlu dokumen usaha? Belum diputuskan.
- Harga & masa berlaku.
- Apakah pencabutan badge menghapus jejaknya di listing lama (tidak — objek
  append-only), dan bagaimana UI menampilkan listing terbit-saat-berbadge yang
  badge-nya kini dicabut.
