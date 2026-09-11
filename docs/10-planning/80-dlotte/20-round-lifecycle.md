# Lifecycle Putaran

> Bagian dari klaster [`README.md`](README.md).

## `LotteRound`

```text
LotteRound {
  round_id,
  group_id,
  periode_ke,
  collector_member_id,
  collector_account_id,
  target_amount_fine_mg,       # nominal_per_periode_fine_mg x jumlah anggota
  deposits: {
    member_id -> { status: unpaid | paid, tx_ref? }
  },
  winner_member_id?,
  status
}
```

## State machine

```mermaid
stateDiagram-v2
    [*] --> Created
    Created --> Collecting: putaran dibuka, collector ditunjuk
    Collecting --> ReadyToRelease: seluruh anggota status paid
    ReadyToRelease --> WinnerAgreed: admin input pemenang manual
    WinnerAgreed --> Released: collector eksekusi transfer pot
    Released --> Closed
    Collecting --> Collecting: member setor (status unpaid -> paid satu per satu)
```

## Created → Collecting

1. Admin grup membuka putaran baru, menunjuk `collector_member_id` sesuai
   `collector_policy` grup (lihat
   [`10-group-and-mode.md#collector-policy`](10-group-and-mode.md#collector-policy)).
2. `target_amount_fine_mg` dihitung otomatis dari
   `nominal_per_periode_fine_mg x jumlah anggota`.
3. Seluruh anggota (termasuk collector, jika collector juga wajib setor
   sesuai kesepakatan grup) berstatus `unpaid`.

## Collecting

- Tiap anggota melakukan transfer intra-pool biasa ke
  `collector_account_id` sebesar `nominal_per_periode_fine_mg` (lihat
  [`30-deposit-and-custody.md`](30-deposit-and-custody.md)).
- DLotte menandai `deposits[member_id].status = paid` dan mencatat
  `tx_ref` begitu transfer intra-pool tersebut committed di DWallet.
- **DILARANG** DLotte menandai `paid` tanpa `tx_ref` yang valid dari DWallet
  — status setoran selalu berasal dari transaksi nyata, bukan klaim manual.
- Tidak ada tenggat waktu yang ditegakkan aplikasi; keterlambatan dan
  konsekuensinya murni kesepakatan komunitas (lihat
  [`README.md`](README.md#keputusan-inti-v1) poin 5).

## ReadyToRelease

Status berpindah otomatis begitu seluruh anggota `paid`. **Default v1**:
tidak ada rilis parsial — putaran menunggu seluruh setoran lunas sebelum
pemenang bisa ditetapkan. Kebijakan override manual (mis. grup sepakat
merilis meski ada yang menunggak) di luar scope v1, lihat
[`50-open-questions.md`](50-open-questions.md).

## WinnerAgreed

Admin grup meng-input `winner_member_id` secara manual setelah kesepakatan
tercapai di luar aplikasi (undian fisik, giliran tetap, atau hasil lelang —
sesuai `mode_label` grup, lihat
[`10-group-and-mode.md#mode-label-bukan-logika`](10-group-and-mode.md#mode-label-bukan-logika)).
`winner_member_id` wajib anggota grup yang belum pernah menang di
`group_id` yang sama.

## Released → Closed

1. Collector mengeksekusi satu transfer intra-pool (pot penuh
   `target_amount_fine_mg`) ke wallet `winner_member_id` — lihat
   [`40-payout-and-partner-redemption.md`](40-payout-and-partner-redemption.md).
2. Setelah transfer committed, `status = Released` lalu `Closed`.
3. Putaran berikutnya (`periode_ke + 1`) dibuka terpisah sebagai
   `LotteRound` baru untuk `group_id` yang sama.
