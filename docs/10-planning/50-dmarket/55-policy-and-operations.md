# Kebijakan Produk, Terms, Privasi, dan Operasi Bisnis

> Bagian dari klaster [`README.md`](README.md). Ini boundary sistem dan policy
> internal, **bukan teks kontrak final atau nasihat hukum**. Terms/EULA/reseller
> agreement wajib direview profesional sebelum penjualan nyata.

## Entitlement kriptografis bukan seluruh kontrak hukum

`LicensePayload` membuktikan device berhak membuka product menurut policy teknis.
Ia tidak otomatis:

- memindahkan hak cipta/source ownership;
- menjamin refund/garansi/support;
- mengganti invoice, bukti pajak, atau pembukuan;
- menyelesaikan sengketa pembayaran;
- menentukan hukum/yurisdiksi yang berlaku.

Semua itu tinggal di dokumen terms/versioned policy di luar ledger, lalu hash-nya
diikat ke ProductDefinition, order, dan private LicensePayload.

## Versioned terms

```text
TermsDocument {
  terms_version,
  product_scope,
  locale,
  content_sha256,
  effective_from,
  publisher_cert_id,
  signature,
}
```

- ProductDefinition menunjuk `terms_version` + `terms_hash`.
- Buyer menandatangani `accepted_terms_hash` dalam OrderRequest.
- LicensePayload menyimpan hash yang sama.
- Perubahan terms tidak retroaktif diam-diam; order baru memakai versi baru.
- Renewal subscription menampilkan/menyetujui terms baru bila hash berubah.
- Lifetime license lama tetap mengacu terms saat pembelian kecuali klausul legal
  final menyatakan mekanisme update yang sah — ini harus direview profesional.

## Reseller agreement

`ResellerCert.reseller_agreement_hash` mengikat delegasi ke agreement version:

- produk/kind/term/quota/harga minimum bila ada;
- larangan berbagi private key;
- kewajiban payment verification dan record retention;
- refund/chargeback responsibility;
- larangan memodifikasi package;
- incident reporting deadline;
- termination dan cascade conditions;
- support/migration responsibilities.

Agreement hash tidak membuat dokumen privat menjadi publik; hanya commitment.

## Kebijakan default buyer

| Area | Default v1 |
|---|---|
| Core license | Lifetime, satu active device binding. |
| Plugin/widget | Lifetime atau subscription sesuai offer. |
| Device migration | Manual verification; cooldown 24 jam; abuse escalation. |
| Refund | Manual sesuai terms seller; refund sukses diikuti revoke. |
| Chargeback/fraud | Seller lapor admin; entitlement dapat direvoke sesuai evidence/policy. |
| Product retired | Tak dijual baru; lifetime existing tetap verify; package mirror/support sesuai published sunset policy. |
| Subscription lapse | Data tidak dihapus; fitur gated sampai renew. |
| Support | Bukan properti kriptografis; SLA/contact ada di offer/terms. |

## Privasi dan retensi

**Global/public store:**

- seller endpoint/cert/offer;
- public event commitments, counters, timestamps;
- tidak ada buyer identity, node key, product purchase, bank data, proof transfer.

**Buyer local vault:**

- LicenseBundle/private payload;
- order messages;
- optional payment proof;
- encrypted backup.

**Seller local order DB:**

- payment reference/proof/notes;
- buyer endpoint dan order history;
- approval/license mapping;
- retention berdasarkan terms/legal review.

Default prototype: payment proof otomatis ditandai untuk purge 180 hari setelah
order selesai, kecuali operator memberi legal/accounting hold. Ini parameter
policy, bukan klaim kewajiban hukum.

## Accounting dan invoice

Payment tetap out-of-band. DMarket v1:

- boleh menyimpan nominal/currency/transfer reference lokal;
- tidak menerbitkan invoice pajak otomatis;
- tidak menghitung pajak/kurs/withholding;
- tidak menjadi source of truth akuntansi;
- menyediakan export CSV order/payment untuk dibukukan sistem lain.

Sebelum launch, owner wajib menentukan workflow invoice/receipt/tax dengan
profesional yang relevan untuk yurisdiksi penjualan.

## Incident ownership

| Incident | Owner utama | Aksi teknis |
|---|---|---|
| Buyer kehilangan device | Seller asal; admin fallback | Verify → migrate/replacement. |
| Reseller key compromise | Reseller lapor, admin/root putuskan | Freeze, revoke cert, inspect fork, cascade scope. |
| Operational signer compromise | Root council | Revoke cert, rotate key, audit issuance/revoke. |
| Package malware/release compromise | Release owner + root council | PackageWithdrawal, rotate release signer, incident notice. |
| Payment dispute | Seller/admin bisnis | Preserve local evidence, refund/revoke sesuai terms. |
| Root share loss | Root council | Recovery drill/rotation; jangan improvisasi threshold. |

## Vertikal marketplace: posisi DLabs & tanggung jawab penjual (2026-08-06)

Sejak DMarket menampung jual-beli barang fisik antar peer
([`02-ecosystem-concept.md`](02-ecosystem-concept.md)), posisi hukum/operasional
DLabs perlu dinyatakan eksplisit — dan **berbeda** dari posisinya di vertikal
lisensi (di sana DLabs memang penjual).

**Posisi DLabs di vertikal marketplace:** penyedia perangkat lunak, bukan
operator marketplace. Ia tidak menerbitkan listing, tidak memegang dana, tidak
mengatur pengiriman, tidak menengahi sengketa, dan tidak mengambil komisi
transaksi — secara arsitektur memang tak ada titik di mana ia bisa.

**Tanggung jawab penjual** (wajib masuk terms sebelum fitur ini dirilis):

- kebenaran deskripsi, ketersediaan, dan legalitas barang;
- pemenuhan pesanan, pengiriman, dan penanganan retur;
- **kewajiban pajak dan perizinan usaha yang berlaku baginya.** Arsitektur P2P
  menghapus perantara platform; ia tidak menghapus kewajiban pelaporan siapa
  pun. Perangkat lunak ini DILARANG diposisikan sebagai sarana menghindari
  pelaporan;
- perlakuan atas data pribadi pembeli yang ia terima (alamat, telepon) — penjual
  jadi pengendali data untuk pesanannya sendiri.

**Kebijakan verified badge** (prasyarat sebelum badge pertama dijual, lihat
[`52-marketplace/20-verified-badge.md`](52-marketplace/20-verified-badge.md)):

- proses pemeriksaan identitas tertulis, termasuk tingkat pemeriksaan tiap tier;
- penyimpanan dokumen identitas **di luar jaringan P2P**, dengan retensi & purge
  yang ditetapkan — yang menyebar hanya cert-nya;
- kebijakan pencabutan: sebab yang memicu pencabutan, siapa yang memutuskan, dan
  komitmen bahwa pencabutan benar-benar dijalankan saat ada penipuan terbukti
  (tanpa itu, badge berbayar hanya menjual kesan);
- kebijakan pengembalian biaya badge bila dicabut;
- bahasa pemasaran badge yang tidak menjanjikan jaminan barang.

**Retensi PII pesanan**: alamat & kontak penerima disimpan lokal selama pesanan
berjalan + masa sengketa wajar, lalu ditawarkan untuk dihapus. Jangan menyimpan
selamanya "untuk riwayat".

## Gate sebelum penjualan nyata

- final Terms/EULA dan privacy notice direview profesional;
- reseller agreement final + incident contacts;
- refund/migration/support policy dipublikasikan;
- accounting/invoice/tax workflow ditetapkan;
- retention/purge/export diuji;
- buyer dapat melihat dan export accepted terms + LicenseBundle;
- admin dapat membuktikan offer/order/approval hash chain tanpa membuka data ke mesh.

