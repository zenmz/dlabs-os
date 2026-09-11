# DMarket sebagai Ekosistem P2P — Konsep, Vertikal, dan Batas

> Bagian dari klaster [`README.md`](README.md). Dokumen ini **front door konsep**
> klaster: baca ini sebelum dokumen teknis mana pun, karena ia menentukan
> dokumen mana yang berlaku untuk pekerjaanmu.
>
> - **Tanggal**: 2026-08-06
> - **Pemicu**: pemilik produk memutuskan DMarket tidak berhenti sebagai kanal
>   penjualan lisensi DLabsOS, tapi jadi **platform & ekosistem jual-beli P2P** —
>   termasuk barang fisik antar peer, dengan pencarian penjual lewat P2P network.
> - **Dampak**: klaster dokumen ini direstrukturisasi (kernel commerce vs
>   vertikal) di hari yang sama. Jalur lisensi yang sudah berjalan **tidak
>   berubah** — ia jadi salah satu vertikal, bukan lagi identitas DMarket.

## 1. Satu kernel, dua vertikal

DMarket sekarang punya dua kelas transaksi yang berbagi fondasi sama tapi
**berakhir berbeda**:

| | Vertikal **lisensi** | Vertikal **marketplace** |
|---|---|---|
| Yang dijual | Lisensi DLabsOS core, plugin, widget | Barang fisik antar peer (contoh: sapu, baju, makanan) |
| Siapa yang boleh menjual | Pemegang cert berantai ke root DLabs (operational signer/reseller) | **Siapa saja**, listing self-signed pakai identitas endpoint |
| Objek akhir transaksi | `IssuerEvent` + `LicenseBundle` → entitlement | Bukti serah-terima ditandatangani kedua pihak |
| Yang menjamin | Rantai kriptografis sampai root | **Tidak ada yang menjamin** — reputasi + tanggung jawab penjual |
| Dokumen | [`50-license/`](50-license/README.md) | [`52-marketplace/`](52-marketplace/README.md) |

Yang **dipakai bersama** (kernel commerce, dokumen di root klaster ini):
identitas peer & rantai trust ([`10-trust-chain.md`](10-trust-chain.md)), katalog
& discovery ([`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md)),
protokol order ([`35-order-protocol.md`](35-order-protocol.md)), reputasi
([`38-reputation-and-trust-graph.md`](38-reputation-and-trust-graph.md)),
proteksi key ([`45-key-protection.md`](45-key-protection.md)), dan invariant
([`05-design-invariants.md`](05-design-invariants.md)).

```mermaid
flowchart TB
    subgraph K["Kernel commerce (dipakai dua vertikal)"]
        Id["Identitas peer<br/>iroh endpoint key"]
        Cat["Katalog + discovery<br/>feed & search P2P"]
        Ord["Order protocol<br/>mailbox terenkripsi"]
        Rep["Reputasi<br/>web of trust lokal"]
    end
    subgraph L["Vertikal lisensi"]
        Root["Root DLabs M-of-N"] --> Cert["Operational/Reseller cert"]
        Cert --> Ent["Entitlement + ctx.license"]
    end
    subgraph M["Vertikal marketplace"]
        Listing["Listing self-signed"] --> Ful["Serah-terima + sengketa"]
    end
    K --> L
    K --> M
    Root -. "cert berbayar" .-> Badge["Verified badge penjual"]
    Badge -. "tampil di" .-> Listing
```

## 2. Siapa boleh berjualan

**Keputusan (2026-08-06): listing marketplace self-signed, permissionless.**
Penjual menandatangani listing-nya dengan identitas endpoint P2P miliknya
sendiri — tidak ada cert dari DLabs, tidak ada pendaftaran, tidak ada
persetujuan.

Alasan: alternatifnya (wajib cert dari DLabs seperti reseller lisensi) membuat
DLabs jadi **gerbang de facto** setiap penjual — persis peran perantara yang
ingin dihindari, sekaligus tak mungkin diskalakan ke ribuan penjual dan menarik
tanggung jawab hukum atas siapa yang "disetujui".

Konsekuensi yang diterima sadar: siapa pun bisa memasang listing palsu, dan
listing itu gratis dibuat. Penanganannya ada di **sisi penerima** (apa yang kamu
simpan & tampilkan), bukan di gerbang penerbitan — lihat
[`52-marketplace/00-listing-and-seller.md`](52-marketplace/00-listing-and-seller.md)
dan [`38-reputation-and-trust-graph.md`](38-reputation-and-trust-graph.md).

## 3. Model pendapatan DLabs

Dua sumber, dua-duanya lewat rantai lisensi yang sudah jalan — **tidak ada
mekanisme pembayaran baru** yang perlu dibangun:

1. **Lisensi produk DLabs** — core, plugin, widget. Vertikal
   [`50-license/`](50-license/README.md), sudah terimplementasi.
2. **Verified badge penjual (berbayar)** — penjual marketplace boleh membeli
   badge terverifikasi; badge diterbitkan sebagai cert bermasa-berlaku lewat
   ceremony yang sama dengan cert lain. Detail:
   [`52-marketplace/20-verified-badge.md`](52-marketplace/20-verified-badge.md).

DLabs **tidak** mengambil komisi transaksi, karena secara arsitektur ia memang
tidak berada di jalur transaksi — tak ada titik di mana ia bisa (atau berhak)
memotong.

## 4. Batas tanggung jawab — WAJIB dipegang implementasi

Ini bagian yang paling gampang tergelincir saat menulis UI, jadi dinyatakan
normatif:

- DLabs **bukan** operator marketplace, **bukan** perantara transaksi, dan
  **tidak** menyediakan escrow.
- DLabs **tidak menjamin** barang ada, dikirim, atau sesuai deskripsi.
- DLabs **tidak menengahi sengketa**. Sistem hanya mencatat klaim ber-tanda
  tangan; penyelesaiannya urusan para pihak.
- Verified badge menyatakan **identitas penjual pernah diperiksa DLabs** — badge
  DILARANG ditampilkan dengan cara yang mengesankan jaminan barang, pengiriman,
  atau uang kembali.
- Kewajiban pajak, perizinan, dan legalitas barang ada pada **penjual**.
  Arsitektur P2P menghapus perantara platform; ia tidak menghapus kewajiban
  pelaporan siapa pun. Sistem ini DILARANG dirancang, dinamai, atau dipasarkan
  sebagai sarana menghindari pelaporan.
- Barang yang peredarannya diatur/dilarang hukum tetap tanggung jawab penjual;
  DLabs tidak memfilternya, dan ketiadaan filter bukan bentuk persetujuan.

## 5. Sifat search P2P — dipeluk, bukan dilawan

Pencarian di jaringan P2P punya dua sifat yang **tidak akan pernah** hilang
dengan implementasi yang lebih baik:

1. **Tidak pernah lengkap.** Kamu hanya menemukan penjual yang terjangkau lewat
   peer yang kamu kenal atau yang sedang tersambung. Tak ada indeks global.
2. **Tidak pernah netral.** Karena listing gratis dibuat, urutan hasil mau tak
   mau bersandar pada kepercayaan/kedekatan sosial, bukan relevansi murni —
   kalau tidak, hasil pencarian akan dikuasai pembuat listing terbanyak.

Positioning yang dipilih: **marketplace lingkaran kenal yang melebar**, bukan
"cari apa saja di seluruh dunia". UI DILARANG menampilkan hasil pencarian
seolah-olah itu daftar lengkap penawaran yang ada. Detail mekanisme:
[`32-market-catalog-and-discovery.md`](32-market-catalog-and-discovery.md).

## 6. Yang ekosistem ini tetap bukan

Diwarisi dari [`00-overview.md`](00-overview.md) dan masih berlaku penuh:
bukan blockchain/token, bukan payment gateway atau escrow, bukan DRM keras,
bukan server pusat yang harus online, bukan storefront web publik anonim.

Tambahan khusus vertikal marketplace:

- Bukan penyedia pengiriman/logistik — resi & kurir di luar sistem.
- Bukan sistem rating terpusat: **tidak ada skor global**, tiap node menghitung
  reputasi versinya sendiri.
- Bukan penjamin identitas asli penjual, kecuali sebatas yang dinyatakan badge.

## 7. Urutan pengerjaan

Urutan yang dipilih pemilik produk (2026-08-06): **jalur package lisensi dulu,
discovery/marketplace menyusul** — lihat [`70-next-steps.md`](70-next-steps.md).
Dokumen marketplace ditulis lebih dulu justru supaya keputusan konsep tidak
diambil diam-diam lewat kode saat gilirannya tiba.
