# Mockup — Ajukan Recovery (Sisi Pemohon)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#recovery-devicespend-key-hilang).
> Rujukan: [`../../../32-wallet-mechanism.md`](../../../32-wallet-mechanism.md#recovery-berbasis-trustnet),
> [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#devicespend-key-hilang).

Layar untuk member yang kehilangan akses device/spend key dan ingin memulihkan
wallet di device baru. Ini **sisi pemohon** saja — sisi guardian yang
mengonfirmasi/menolak ada di
[`../../10-member/20-guardian/00-approve-recovery.md`](../../10-member/20-guardian/00-approve-recovery.md)
dan **tidak** digambar di sini.

Prinsip yang tidak boleh diregresi:

- **Recovery berbasis TrustNet, bukan seed phrase.** Pemulihan butuh quorum
  guardian member yang mengonfirmasi pemilik + cooling-off, bukan sekadar
  memasukkan frasa cadangan.
- **Mengajukan recovery membekukan account** (`frozen_recovery_pending`) sampai
  proses selesai — mencegah penyalahgunaan saat status kepemilikan ambigu.
- **Saldo tidak berubah** setelah recovery selesai; yang berganti hanya spend
  key / binding version. Key lama di-retire.
- **Seluruh member pool menerima notice** — recovery terlihat sebagai event
  publik, bukan transfer diam-diam (mitigasi recovery abuse).

## Ajukan recovery (device baru, tanpa akses device lama)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Pulihkan Wallet                          │
├──────────────────────────────────────────────────────────┤
│  Kehilangan akses ke device / spend key kamu?              │
│                                                            │
│  Identitas kamu di TrustDirectory:                         │
│  👤 Siti Aminah · member_id: member_882a…                  │
│     Pool: Komunitas Bandung                                │
│                                                            │
│  ⚠ Mengajukan recovery akan MEMBEKUKAN account kamu        │
│    (frozen_recovery_pending) sampai proses selesai:        │
│      • transfer/exchange/redemption dinonaktifkan          │
│      • butuh konfirmasi guardian + cooling-off             │
│      • seluruh member pool menerima notice recovery ini    │
│                                                            │
│                    [ Batal ]   [ Ajukan Recovery ]         │
╰──────────────────────────────────────────────────────────╯
```

## Menunggu guardian + cooling-off (account frozen)

Setelah diajukan, account beku. Wallet menampilkan progres quorum guardian dan
sisa cooling-off. Keduanya harus terpenuhi sebelum issuer menerbitkan binding
baru.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Pulihkan Wallet                          │
├──────────────────────────────────────────────────────────┤
│  🔒 Account frozen_recovery_pending                        │
│                                                            │
│  Guardian yang perlu mengonfirmasi pemilik:                │
│  ✓ Rani Wijaya      — dikonfirmasi                         │
│  ⋯ Dedi Kurniawan   — menunggu                             │
│                                                            │
│  Progress quorum: ●○  (1/2 guardian)                       │
│                                                            │
│  ┌─ Cooling-off ────────────────────────────────────────┐ │
│  │  Berakhir dalam: 68 jam 12 menit                      │ │
│  │  (default pool: 72 jam sejak pengajuan)               │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  📢 Seluruh member pool menerima notice recovery ini —     │
│     ini bukan transfer biasa, terlihat sebagai recovery    │
│     event. Kalau ini BUKAN kamu, hubungi issuer/guardian.  │
╰──────────────────────────────────────────────────────────╯
```

## Selesai — binding version baru, saldo tetap

Setelah quorum + cooling-off terpenuhi, issuer menerbitkan binding version baru.
Spend key baru dibuat di device ini; key lama di-retire permanen.

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Pulihkan Wallet                          │
├──────────────────────────────────────────────────────────┤
│  ✅ Recovery selesai                                        │
│                                                            │
│  ✓ Spend key baru dibuat di device ini                     │
│  ✓ Spend key lama di-retire (tidak bisa dipakai lagi)      │
│  ✓ Binding version baru diterbitkan issuer                 │
│                                                            │
│  Saldo TIDAK berubah:  5.230.000 fine mg                   │
│                                                            │
│                              [ Buka Dashboard → ]          │
╰──────────────────────────────────────────────────────────╯
```

## Kalau pengajuan mencurigakan (recovery abuse)

Guardian dapat menolak — mitigasi dari
[`../../../15-threat-model.md`](../../../15-threat-model.md) baris "Recovery
abuse". Dari sisi pemohon (yang mungkin justru penyerang), recovery berhenti
dan butuh dispute resolution manual.

```text
│  ⚠ Dedi Kurniawan menandai pengajuan ini mencurigakan.     │
│    Recovery dihentikan — butuh dispute resolution manual    │
│    lewat governance pool. Account tetap frozen sementara.   │
```

## Catatan UX

- **Konsekuensi freeze diperlihatkan sebelum submit**, bukan kejutan setelahnya
  — holder harus tahu account akan beku.
- **Progres transparan**: quorum guardian (●/○) + countdown cooling-off dalam
  satu layar, supaya pemohon tahu persis apa yang ditunggu.
- **Saldo tetap ditegaskan** di layar selesai — kecemasan utama holder yang
  kehilangan key adalah "apakah emas saya hilang"; jawabannya tegas: tidak.
- **Notice publik dibingkai sebagai fitur keamanan**, bukan kebocoran privasi —
  justru itu yang membuat recovery diam-diam oleh penyerang sulit.
- Sisi guardian (konfirmasi/tolak) ada di
  [`../../10-member/20-guardian/00-approve-recovery.md`](../../10-member/20-guardian/00-approve-recovery.md).
  Kasus member meninggal/tidak dapat bertindak adalah alur suksesi terpisah
  (lihat flow-map), bukan recovery ini.
