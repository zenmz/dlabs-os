# Governance Root — Mockup Console Multisig Founder

> Bagian dari klaster [`../../README.md`](../../README.md). **Status: eksplorasi
> konsep, bukan spec final.** Semua layar di folder ini dibayangkan sebagai
> **console elevated** — window terpisah dari plugin holder biasa, dipakai
> founder pool yang memegang salah satu share key governance root. State selain
> happy path dirujuk ke [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md).

Folder `00-governance-root/` adalah sudut pandang **governance root pool** —
kuorum founder (M-of-N multisig, mis. 3-of-5) yang memegang otoritas paling
tinggi *di dalam* satu pool. Perannya bukan operasi harian: issuer yang men-
sequence block, custodian yang memegang logam, auditor yang merekonsiliasi.
Governance root cuma turun tangan pada keputusan **konstitusional** pool —
mengubah aturan high-risk, memilih chain sah saat issuer fork, menandai member
suspended, mengadjudikasi klaim warisan tanpa beneficiary, dan meminta reissue
cert. Karena setiap aksi butuh kuorum tanda tangan, layar ini menonjolkan
**progress multisig** (siapa sudah tanda tangan, berapa lagi), **review period**
sebelum aksi berlaku, dan **transparansi directory** (setiap keputusan jadi
signed notice yang bisa diverifikasi seluruh member). Yang **tidak** ada di sini:
otoritas sepihak satu orang, dan intervensi DLabs Root CA — DLabs cuma
mengesahkan genesis/reissue, bukan mengadili urusan internal pool.

## Daftar file (8 layar governance root)

| # | File | Isi |
|---|---|---|
| 1 | [`00-proposal-create.md`](00-proposal-create.md) | Ajukan proposal perubahan high-risk: kategori, nilai sekarang→diusulkan, alasan, review period. |
| 2 | [`10-proposal-review-quorum.md`](10-proposal-review-quorum.md) | Review period countdown + diskusi member, approval kuorum (progress tanda tangan), effective sequence + signed directory notice. |
| 3 | [`20-genesis-prep-submit.md`](20-genesis-prep-submit.md) | Sisi founder: rakit komponen genesis pool baru, bayar genesis fee one-time fiat, submit ke DLabs Root CA. |
| 4 | [`30-fork-resolution.md`](30-fork-resolution.md) | Adjudikasi fork issuer intra-pool: kumpulkan block konflik, pilih last-uncontested checkpoint, korroborasi auditor, tanda tangani `ForkResolution` M-of-N. |
| 5 | [`40-member-suspension.md`](40-member-suspension.md) | Tandai member/wallet suspended atau reinstate dengan alasan; histori tetap terlihat. |
| 6 | [`50-succession-adjudication.md`](50-succession-adjudication.md) | Jalur B (tanpa beneficiary): adjudikasi klaim ahli waris atas bukti hukum off-protocol + pengetahuan komunitas, review period, hasil `recovery_adjustment`. |
| 7 | [`60-reissue-request.md`](60-reissue-request.md) | Saat cert Root CA expired/isolated: minta reissue manual (approve-nya di sisi DLabs). |

## Prinsip yang dipegang semua layar di sini

- **M-of-N, bukan satu orang.** Tidak ada tombol yang efektif dengan satu klik
  satu founder — semua aksi konstitusional butuh kuorum tanda tangan.
- **Fork intra-pool diadili governance root, bukan Root CA DLabs.** DLabs hanya
  relevan kalau fork sudah menyentuh `SettlementCommit` lintas-pool.
- **Genesis fee = satu-satunya fee fiat wajib** dan sifatnya one-time; renewal
  cert tidak menambah fee ini lagi.
- **Tidak ada escheat otomatis.** Saldo yang tak diklaim ditentukan pool policy,
  bukan disita default protokol.
