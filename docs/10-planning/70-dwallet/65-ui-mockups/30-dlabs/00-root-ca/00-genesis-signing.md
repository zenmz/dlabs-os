# Mockup — Signing Ceremony Genesis (Root CA)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#root-ca-cert-lifecycle-masa-berlaku--auto-renewal)
> (titik masuk sebelum `active`). Rujukan:
> [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool),
> [`../../../40-network-and-issuer-fees.md`](../../../40-network-and-issuer-fees.md#genesis-fee--satu-satunya-fee-fiat-yang-wajib-bukan-opsional).

Ini **sisi Root CA** dari genesis — kebalikan layar founder di
[`../../20-pool/00-governance-root/20-genesis-prep-submit.md`](../../20-pool/00-governance-root/20-genesis-prep-submit.md)
yang merakit dan mengirim paket. Di sini kuorum DLabs menerima paket itu,
**memverifikasi** kelengkapan komponen dan keabsahan `governance pubkey`, lalu
menandatanganinya sebagai satu-satunya pengesah network. Yang perlu ditegaskan
di UI: DLabs **bukan** operator pool ini — begitu genesis disahkan, DLabs tidak
memegang kendali harian apa pun. Root CA cuma menerbitkan sertifikat root yang
membuat pool dikenal seluruh network; menolaknya tidak mematikan pool (pool
tetap jalan teknis), cuma membuatnya terisolasi dari settlement lintas-pool.
Karena key Root CA adalah key paling privileged di sistem, tanda tangan di sini
selalu **ceremony M-of-N cold**, bukan satu klik satu orang.

## Antrean genesis package masuk

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Root CA — Antrean Genesis                  │
├──────────────────────────────────────────────────────────┤
│  Ceremony cold · kuorum DLabs 3-of-5 · sesi offline         │
│                                                            │
│  ┌─ Menunggu verifikasi (2) ──────────────────────────── ┐ │
│  │  gen_2026_007  Koperasi Perak Solo    diterima 25 Jul   │ │
│  │  gen_2026_008  Paguyuban Emas Kudus   diterima 25 Jul   │ │
│  └────────────────────────────────────────────────────┘  │
│  ┌─ Dalam ceremony (1) ──────────────────────────────── ┐ │
│  │  gen_2026_006  Koperasi Emas Blitar   ✍ 2/3 tanda tangan│ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ⚠ Verifikasi paket dulu sebelum key kuorum dibuka.         │
│                              [ Buka gen_2026_007 → ]        │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: antrean pisah "menunggu verifikasi" vs "dalam ceremony" — key cold
baru dipakai setelah verifikasi lolos, supaya kuorum tidak menandatangani paket
yang belum diperiksa. Genesis fee one-time fiat sudah dibayar off-ledger di sisi
founder (lihat rujukan
[`40-network-and-issuer-fees.md`](../../../40-network-and-issuer-fees.md#genesis-fee--satu-satunya-fee-fiat-yang-wajib-bukan-opsional));
Root CA cuma mengecek konfirmasinya, bukan memproses pembayaran di layar ini.

## Verifikasi komponen genesis

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Root CA — Verifikasi gen_2026_007          │
├──────────────────────────────────────────────────────────┤
│  Pool: Koperasi Perak Solo                                  │
│                                                            │
│  Keabsahan governance pubkey:                               │
│  ✓ Governance pubkey well-formed (M-of-N 3-of-5 dideklar.)   │
│  ✓ Bukan pubkey yang sudah terdaftar pool lain               │
│  ✓ Genesis fee one-time fiat — konfirmasi off-ledger diterima│
│                                                            │
│  Kelengkapan paket:                                         │
│  ✓ Founder member list (4 orang) + min. introducer (2)       │
│  ✓ Issuer / Custodian / Assayer certificate                  │
│  ✓ DLabs member + billing certificate                         │
│  ✓ Asset spec (silver-999, registry kanonik) + fee policy    │
│  ✓ TrustDirectory genesis checkpoint                          │
│                                                            │
│  Semua komponen lolos. Root CA hanya mengesahkan governance   │
│  pubkey — bukan mengaudit operasi internal pool.             │
│                                                            │
│                              [ Lanjut ke Ceremony → ]       │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: checklist di sini **cermin** checklist founder, tapi framing-nya
verifikasi ("apakah sah") bukan perakitan ("apakah lengkap"). Asset spec dicek
harus dari registry kanonik DLabs (bukan didefinisikan pool sendiri) — konsisten
dengan [`../../../20-trust-architecture.md`](../../../20-trust-architecture.md#bootstrap).
Satu komponen gagal → tombol ke ceremony nonaktif, arahkan ke tab Tolak.

## Ceremony M-of-N — kumpulkan tanda tangan

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Root CA — Ceremony gen_2026_007            │
├──────────────────────────────────────────────────────────┤
│  Menandatangani: root-ca-cert untuk Koperasi Perak Solo     │
│  Masa berlaku cert: 12 bulan (not_after 25 Jul 2027)         │
│                                                            │
│  Kuorum 3-of-5:                                            │
│  ✓ Share 1 — Andra        ditandatangani 25 Jul 14:02       │
│  ✓ Share 2 — Bima         ditandatangani 25 Jul 14:05       │
│  ⋯ Share 3 — Citra        menunggu (kamu)                   │
│  ○ Share 4 — Dewi                                          │
│  ○ Share 5 — Eka                                          │
│                                                            │
│  🔒 Key cold-mu terbaca dari perangkat air-gapped ini saja.  │
│                                                            │
│               [ Tolak Paket ]  [ ✍ Tanda Tangani Share 3 ]  │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: progress kuorum eksplisit (siapa sudah/belum), sama pola console
governance root pool. Masa berlaku 12 bulan ditampilkan **sebelum** tanda tangan
supaya penandatangan sadar cert ini akan masuk siklus auto-renewal (lihat
[`10-cert-lifecycle.md`](10-cert-lifecycle.md)). Tombol Tolak tetap tersedia di
sini kalau salah satu penandatangan menemukan alasan menolak di menit akhir.

## Genesis disahkan — pool resmi masuk network

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Root CA — Ceremony gen_2026_007            │
├──────────────────────────────────────────────────────────┤
│  ✅ genesis_signed — Koperasi Perak Solo resmi masuk network  │
│                                                            │
│  Sertifikat:  root-ca-cert_2026_007                          │
│  Kuorum:      3/3 terpenuhi (Andra, Bima, Citra)             │
│  Berlaku:     25 Jul 2026 → 25 Jul 2027                       │
│                                                            │
│  Pool ini sekarang bisa exchange dengan pool lain yang        │
│  disahkan Root CA yang sama. Kendali harian sepenuhnya di     │
│  governance root pool — DLabs tidak mengoperasikan apa pun.   │
│                                                            │
│  📢 Signed directory notice dikirim ke network.               │
│                              [ Kembali ke Antrean ]         │
╰──────────────────────────────────────────────────────────╯
```

## Ditolak Root CA

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Root CA — Tolak gen_2026_007               │
├──────────────────────────────────────────────────────────┤
│  ✕ Genesis ditolak DLabs Root CA                             │
│                                                            │
│  Alasan (akan tampil ke founder pool):                       │
│  ┌────────────────────────────────────────────────────┐  │
│  │ Sertifikat custodian belum terverifikasi terhadap      │  │
│  │ registry assayer. Lengkapi lalu submit ulang.          │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  ℹ Pool ini TETAP bisa berjalan teknis tapi terisolasi dari   │
│    settlement network sampai disubmit ulang dan disahkan.     │
│    Penolakan BUKAN pembekuan — DLabs tak menyentuh aset pool.  │
│                                                            │
│                              [ Kirim Penolakan ]           │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: alasan penolakan wajib diisi dan dikirim ke founder — konsisten
dengan alur perbaikan-lalu-submit-ulang di sisi mereka. Bahasa banner sengaja
menegaskan "penolakan ≠ pembekuan": pool terisolasi identik dengan pool yang
belum pernah disahkan (Pool X di
[`20-trust-architecture.md`](../../../20-trust-architecture.md#dlabs-sebagai-root-ca--pengesah-tunggal-pool)),
bukan pool yang asetnya disita.
