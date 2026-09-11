# Mockup — Issuer Wind-down & Outage (Sisi Issuer)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#transfer-intra-pool).
> Rujukan: [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#issuer-berhenti-beroperasi).

Ini **console operator/issuer** — layar yang membedakan dua situasi yang gampang
tertukar tapi konsekuensinya jauh berbeda:

1. **Outage sementara** — issuer unreachable tapi tidak fork. Ini **kondisi
   normal jaringan, bukan insiden**: transaksi baru cuma `queued`, tidak ada
   takeover, balance tidak berubah.
2. **Berhenti permanen** — outage melewati **unavailability window** pool
   policy, atau issuer eksplisit `wind_down`. **Baru di sini** successor
   diaktifkan, lewat recovery certificate yang **dipicu governance root** (bukan
   otomatis oleh timer — window cuma syarat, keputusan tetap governance).

Di kedua kasus **balance member tidak berubah**, dan outstanding fiat invoice
tetap bisa diaudit & diselesaikan.

## Outage sementara — queue, bukan insiden

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Status Availability            │
├──────────────────────────────────────────────────────────┤
│  ○ Issuer unreachable — 00:12:40                           │
│                                                            │
│  Ini BUKAN insiden fork. Yang terjadi:                     │
│    • Transaksi baru → queued (tidak final, tidak hilang)   │
│    • Tidak ada takeover successor                          │
│    • Balance member tidak berubah                          │
│                                                            │
│  Unavailability window pool: 72 jam                        │
│  Terpakai: 00:12:40  ▸ jauh dari ambang takeover           │
│                                                            │
│  Begitu online kembali, antrean diproses (intent_id        │
│  idempoten) di [ ledger sequencer ](20-ledger-sequencer.md).│
╰──────────────────────────────────────────────────────────╯
```

## Ambang mendekati — window hampir habis

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Unavailability Window          │
├──────────────────────────────────────────────────────────┤
│  ⚠ Outage 68 jam — mendekati unavailability window (72 jam)│
│                                                            │
│  Kalau window terlewati, GOVERNANCE ROOT dapat memutuskan  │
│  mengaktifkan successor (bukan otomatis oleh timer).        │
│  Belum ada takeover. Antrean masih tumbuh.                 │
│                                                            │
│  Governance root: M-of-N multisig founder.                 │
╰──────────────────────────────────────────────────────────╯
```

## Wind-down eksplisit — issuer berhenti permanen

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Wind-down                      │
├──────────────────────────────────────────────────────────┤
│  Issuer mendeklarasikan wind_down (berhenti permanen).     │
│                                                            │
│  Konsekuensi saat wind_down aktif:                         │
│    ⛔ Mint/exchange baru dibekukan                          │
│    ✓  Balance member TIDAK berubah                         │
│    ⋯  Sequencing + redemption dialihkan ke successor        │
│       lewat recovery certificate (dipicu governance root)  │
│    ✓  Outstanding fiat fee invoice/accrual tetap dapat     │
│       diaudit & diselesaikan                                │
│                                                            │
│  ✍ Deklarasi wind_down butuh konfirmasi governance root,   │
│    bukan tombol sepihak operator.                          │
│                                                            │
│                        [ Batal ]  [ Ajukan ke governance ] │
╰──────────────────────────────────────────────────────────╯
```

## Successor takeover (dipicu governance)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Operator — Successor Takeover            │
├──────────────────────────────────────────────────────────┤
│  RecoveryCertificate ditandatangani governance root:       │
│    successor_issuer_id: issuer-cadangan.koperasi-bandung.id│
│    new_ledger_epoch:    4                                  │
│                                                            │
│  ✓ Successor ambil alih sequencing + redemption            │
│  ✓ Balance member dibawa utuh ke epoch baru               │
│  ⚠ Kalau reserve shortfall: checkpoint menampilkan         │
│    kekurangan; pool tentukan recovery allocation transparan│
│                                                            │
│  Ini BEDA dari fork resolution (issuer kompromi) — di sini │
│  issuer berhenti, bukan bercabang. Lihat banner incident:  │
│    [ Incident banner ](../../00-shared/20-incident-banner.md)│
╰──────────────────────────────────────────────────────────╯
```

## Catatan UX

- **Outage ≠ insiden**: layar outage sengaja tenang (netral/kuning ringan),
  bukan merah. Menakut-nakuti operator saat outage normal bikin overreaction
  (takeover prematur) yang justru berbahaya.
- **Timer bukan pengambil keputusan**: UI harus jelas bahwa unavailability
  window cuma **syarat**, keputusan takeover tetap governance root — jangan
  tampilkan countdown yang seolah otomatis meng-handover di 00:00.
- **Balance selalu utuh** ditegaskan di setiap state — ini kepastian utama yang
  operator (dan lewat dia, member) butuh dengar di situasi paling menegangkan.
- **Wind-down vs fork dibedakan**: wind-down = issuer berhenti sukarela/permanen
  (jalur tenang lewat successor); fork = issuer kompromi/bercabang (jalur
  suspension merah, `ForkResolution`). Keduanya pakai recovery cert tapi konteks
  dan urgensinya beda — jangan disamakan di UI.
- **Outstanding invoice tetap hidup**: bahkan saat wind-down, tagihan fiat yang
  belum lunas tetap bisa diselesaikan — bukan dihapus. Tautkan ke
  [`50-fee-billing-console.md`](50-fee-billing-console.md).
