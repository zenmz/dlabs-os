# Mockup — Konfirmasi Recovery (Sisi Guardian)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#recovery-devicespend-key-hilang).
> Rujukan: [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#devicespend-key-hilang),
> [`../../../32-wallet-mechanism.md`](../../../32-wallet-mechanism.md#recoverypolicy-dan-pendaftaran-guardian).

Layar ini muncul di app member biasa ketika **member yang menjadikan kamu
guardian mengajukan recovery** (sisi pemohon: holder
[`../00-holder/100-recovery-request.md`](../00-holder/100-recovery-request.md)).
Kamu jadi guardian karena dulu menandatangani ack di `RecoveryPolicy`-nya — jadi
peran ini tidak bisa dipaksakan sepihak. Tugasmu: memutuskan apakah pemohon
benar-benar si pemilik. Karena pool identity-known, kamu mengenal orangnya;
kalau ada yang janggal (bukan dia yang menghubungi, cerita tidak masuk akal),
kamu bisa **menghentikan** recovery, bukan sekadar tidak ikut. Recovery yang
kamu konfirmasi selalu jadi recovery event visible di directory — bukan transfer
diam-diam.

## Notifikasi: permintaan recovery masuk

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Permintaan Recovery                      │
├──────────────────────────────────────────────────────────┤
│  🔒 Siti Aminah mengajukan pemulihan wallet                  │
│     Kamu terdaftar sebagai salah satu guardian-nya.          │
│                                                            │
│  member_id: member_882a…                                    │
│  Diajukan: 25 Jul 2026, 09:10 (device baru)                 │
│  Account terdampak: frozen_recovery_pending                  │
│                                                            │
│  Quorum guardian: ●○ (1/2 dibutuhkan 2)                     │
│                                                            │
│                              [ Nanti ]  [ Tinjau → ]        │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: notifikasi menegaskan account sudah dibekukan (frozen) — supaya
guardian paham ini situasi nyata yang menunggu tindakannya, bukan sekadar info.

## Tinjau pemilik + binding history

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Tinjau Recovery                          │
├──────────────────────────────────────────────────────────┤
│  👤 Siti Aminah · member_882a…                              │
│     Introduced by: Rani, Dedi · member sejak 2024           │
│                                                            │
│  Binding history wallet "Utama":                             │
│  ✓ v1  2024-03  spend key awal (device lama)                │
│  ⋯ v2  DIMINTA  spend key baru (device ini)                 │
│  Saldo (tidak berubah oleh recovery): 5.230.000 fine mg     │
│                                                            │
│  Guardian lain: Dedi Kurniawan (belum merespons)            │
│                                                            │
│  ⚠ Konfirmasi HANYA jika kamu yakin pemohon = Siti Aminah    │
│    yang kamu kenal. Verifikasi lewat kanal yang kamu         │
│    percaya (telepon/tatap muka), bukan cuma chat di app.     │
│                                                            │
│  ○ Aku sudah memverifikasi ini benar Siti Aminah            │
│                                                            │
│         [ ⚠ Tandai Mencurigakan ]  [ ✓ Konfirmasi Pemilik ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: binding history ditampilkan supaya guardian bisa menilai kewajaran
(saldo utuh, versi key jelas). Tombol "Konfirmasi" nonaktif sampai checkbox
verifikasi dicentang. Dua tombol keputusan dibuat setara secara visual —
menandai mencurigakan bukan tindakan kelas dua.

## Sudah konfirmasi — menunggu quorum + cooling-off

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Recovery Dikonfirmasi                    │
├──────────────────────────────────────────────────────────┤
│  ✓ Kamu mengonfirmasi Siti Aminah sebagai pemilik            │
│                                                            │
│  Quorum guardian: ●● (2/2) ✓                                │
│  ✓ Kamu — dikonfirmasi                                      │
│  ✓ Dedi Kurniawan — dikonfirmasi                            │
│                                                            │
│  ┌─ Cooling-off ──────────────────────────────────────── ┐ │
│  │  Berakhir dalam: 68 jam 12 menit (default pool 72 jam)   │ │
│  │  Selama ini pengajuan masih bisa dibatalkan bila ada     │ │
│  │  sanggahan.                                             │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Berikutnya: issuer/recovery quorum memeriksa binding lalu   │
│  menerbitkan binding version baru untuk Siti.               │
│                                          [ Selesai ]         │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: guardian melihat cooling-off tetap berjalan meski quorum terpenuhi —
memperjelas bahwa konfirmasi guardian perlu tapi tidak langsung menyelesaikan
recovery; masih ada issuer + jendela sanggahan.

## Menandai mencurigakan (menghentikan recovery)

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Tandai Mencurigakan                      │
├──────────────────────────────────────────────────────────┤
│  ⚠ Kamu menandai pengajuan recovery ini mencurigakan        │
│                                                            │
│  Alasan (dibagikan ke issuer/governance, bukan ke pemohon): │
│  [ Yang menghubungiku bukan Siti; nomornya berbeda ]        │
│                                                            │
│  ⛔ Efek: recovery DIHENTIKAN. Tidak cukup lagi menunggu      │
│     guardian lain — pengajuan masuk dispute resolution       │
│     manual oleh issuer/governance root.                      │
│                                                            │
│  Account tetap frozen sampai dispute selesai.                │
│                                                            │
│                              [ Batal ]  [ Konfirmasi Tanda ] │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: bahasa menegaskan bobot tindakan — satu guardian yang menandai
mencurigakan sudah cukup menghentikan recovery (mitigasi recovery abuse), tidak
perlu quorum untuk menolak. Alasan diteruskan ke issuer/governance untuk
adjudikasi manual, tidak ke pemohon (agar penyerang tidak belajar menghindari
deteksi). Account tetap frozen — aman by default sampai manusia memutuskan.
