# Mockup — Minta Reissue Cert Manual

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#root-ca-cert-lifecycle-masa-berlaku--auto-renewal).
> Rujukan: [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#cert-renewal-bukan-fee-incident).

Cert Root CA pool bisa jatuh `expired_isolated` kalau threshold auto-renewal
(aktivitas `asset_network_fee` di trailing window) tak terpenuhi sampai
`not_after` lewat. Ini **bukan insiden** — cuma konsekuensi normal pool di bawah
threshold, dan **tidak** menambah genesis fee lagi. Yang hilang hanya kemampuan
exchange lintas-pool; operasi internal (transfer, mint, membership) tetap jalan
penuh di bawah governance root. Layar ini adalah tombol "Minta Reissue Manual"
dari sisi governance. **Approve**-nya ada di sisi DLabs di
[`../../30-dlabs/00-root-ca/10-cert-lifecycle.md`](../../30-dlabs/00-root-ca/10-cert-lifecycle.md)
— governance meminta, DLabs Root CA yang menandatangani.

## State — Cert expired / isolated

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Status Cert Root CA           │
├──────────────────────────────────────────────────────────┤
│  ┌─ Status Root CA ─────────────────────────────────────┐ │
│  │  ✕ Cert EXPIRED sejak 14 Jan 2027                     │ │
│  │  Cert lama : root-ca-cert_2026_003                     │ │
│  │                                                        │ │
│  │  Pool ini kini terisolasi dari settlement network —    │ │
│  │  tidak bisa exchange lintas-pool. Operasi internal      │ │
│  │  (transfer, mint, membership) TIDAK terganggu,          │ │
│  │  sepenuhnya di bawah governance root.                   │ │
│  │                                                        │ │
│  │  ⓘ Ini BUKAN insiden fee & TIDAK menambah genesis fee. │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│                          [ Minta Reissue Manual → ]        │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: teks sengaja menenangkan — expired terbaca dramatis (✕) tapi
disertai penjelasan bahwa kendali pool tetap utuh. Ini mencegah founder panik
mengira pool-nya mati.

## State — Ajukan reissue (tanda tangan kuorum)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Minta Reissue Manual          │
├──────────────────────────────────────────────────────────┤
│  Permintaan reissue cert Root CA — pool Arisan Emas Bandung │
│                                                            │
│  ┌─ Yang dikirim ke DLabs Root CA ──────────────────────┐ │
│  │  Governance root pubkey : gov_pubkey_bdg_2026         │ │
│  │  Issuer / custodian / assayer cert : (masih valid)    │ │
│  │  Cert lama expired       : root-ca-cert_2026_003      │ │
│  │  Tanpa genesis fee baru  : ✓ (one-time sudah dibayar) │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Alasan reissue:                                           │
│  ┌────────────────────────────────────────────────────┐  │
│  │ Aktivitas pool di bawah threshold auto-renewal 90     │  │
│  │ hari; ingin memulihkan kemampuan exchange lintas-pool. │  │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Tanda tangan kuorum: ●●●○○  (3/5 diperlukan)              │
│  ✓ Rani  ✓ Dedi  ✓ Budi  ⋯ Eko  ⋯ Siti                    │
│                                                            │
│                    [ Batal ]  [ Sign — Kirim Permintaan ]  │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: reissue pun butuh kuorum — konsisten dengan prinsip M-of-N. Yang
dikirim menegaskan "tanpa genesis fee baru" supaya founder yakin reissue tidak
menagih ulang biaya one-time.

## State — Menunggu approve DLabs

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Minta Reissue Manual          │
├──────────────────────────────────────────────────────────┤
│  ✅ Permintaan reissue terkirim (sign 3/5)                   │
│                                                            │
│  Status: pending_root_ca_reissue                            │
│  ⋯ Menunggu DLabs Root CA menandatangani cert baru…         │
│                                                            │
│  Selama menunggu, pool tetap beroperasi internal normal;    │
│  cuma exchange lintas-pool yang masih terkunci.            │
│                                                            │
│  Sisi approve DLabs:                                        │
│  ../../30-dlabs/00-root-ca/10-cert-lifecycle.md            │
╰──────────────────────────────────────────────────────────╯
```

## State — Cert baru terbit (isolasi pulih)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet Governance — Status Cert Root CA           │
├──────────────────────────────────────────────────────────┤
│  ✅ Cert baru diterbitkan DLabs Root CA                      │
│                                                            │
│  Cert baru     : root-ca-cert_2027_012                      │
│  Berlaku sampai : 25 Jul 2028                               │
│                                                            │
│  Pool kembali bisa exchange lintas-pool. Tidak ada genesis  │
│  fee yang ditagih — sesuai kebijakan reissue.              │
╰──────────────────────────────────────────────────────────╯
```
