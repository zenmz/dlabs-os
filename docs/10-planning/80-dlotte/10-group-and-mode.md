# Grup, Keanggotaan, dan Mode

> Bagian dari klaster [`README.md`](README.md).

## `LotteGroup`

```text
LotteGroup {
  group_id,
  pool_id,
  asset_spec_id,
  name,
  member_ids[],
  nominal_per_periode_fine_mg,
  interval,                    # mis. mingguan/bulanan, bebas teks kesepakatan
  mode_label: fixed | random | lelang,
  collector_policy: fixed_treasurer | rotating,
  fixed_treasurer_member_id?,  # wajib jika collector_policy = fixed_treasurer
  status: active | closed
}
```

## Keanggotaan

- `member_ids` **wajib** subset member dari `pool_id` yang sama — DLotte
  tidak resolve identity lintas pool. Ini konsisten dengan TrustNet DWallet
  (lihat
  [`../70-dwallet/10-identity-and-trust-net.md`](../70-dwallet/10-identity-and-trust-net.md)):
  semua anggota grup arisan sudah saling dikenal lewat TrustDirectory pool
  yang sama sebelum grup dibuat.
- Grup arisan lintas pool berbeda **di luar scope v1** — butuh mekanisme
  settlement lintas-pool seperti
  [`../70-dwallet/45-cross-pool-exchange.md`](../70-dwallet/45-cross-pool-exchange.md)
  yang belum relevan untuk kebutuhan arisan sederhana.
- Jumlah putaran grup = jumlah anggota (satu putaran satu pemenang, sampai
  semua anggota kebagian giliran).

## Asset spec per grup

Satu grup memilih satu `asset_spec_id` tetap sejak dibuat (emas **atau**
perak, tidak dicampur dalam satu grup) — mengikuti prinsip DWallet bahwa
DWallet "bukan cross-asset marketplace" (lihat
[`../70-dwallet/00-overview.md`](../70-dwallet/00-overview.md#yang-dwallet-bukan)).
`asset_spec_id` harus salah satu entri registry kanonik yang sudah diadopsi
`pool_id` tersebut saat genesis.

## Mode label bukan logika

`mode_label` (`fixed` / `random` / `lelang`) adalah **metadata deskriptif**
yang dipilih pembuat grup untuk menjelaskan kesepakatan komunitas — DLotte
**tidak** mengimplementasikan:

- generator undian/random draw yang authoritative;
- mekanisme lelang (bidding, penawaran, komisi masuk kas);
- validasi bahwa urutan pemenang benar-benar sesuai `mode_label`.

Penentuan pemenang tiap putaran selalu berupa **input manual** oleh
admin/creator grup setelah kesepakatan tercapai di luar aplikasi (lihat
[`20-round-lifecycle.md`](20-round-lifecycle.md#winneragreed)). `mode_label`
murni membantu anggota mengingat aturan main yang mereka sepakati sendiri.

## Collector policy

- `fixed_treasurer` — satu anggota (bendahara) jadi collector di semua
  putaran grup itu.
- `rotating` — collector berpindah tiap putaran mengikuti kesepakatan grup
  (mis. pemenang putaran sebelumnya jadi collector putaran berikutnya).
  DLotte tidak memaksakan aturan rotasi tertentu — admin grup menunjuk
  collector tiap putaran secara manual saat putaran dibuka.

Implikasi custody dari kedua policy ini dijelaskan di
[`30-deposit-and-custody.md`](30-deposit-and-custody.md).
