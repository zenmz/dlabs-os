# Mockup — Klaim Suksesi (Sisi Beneficiary)

> Bagian dari klaster [`../../README.md`](../../README.md). State machine:
> [`../../00-shared/00-flow-map.md`](../../00-shared/00-flow-map.md#suksesi-member-meninggaltidak-dapat-bertindak).
> Rujukan: [`../../../55-governance-recovery-operations.md`](../../../55-governance-recovery-operations.md#member-meninggaltidak-dapat-bertindak),
> [`../../../32-wallet-mechanism.md`](../../../32-wallet-mechanism.md#recoverypolicy-dan-pendaftaran-guardian).

Layar ini muncul di app member biasa ketika kamu — **member aktif** — ditetapkan
sebagai penerima warisan aset seorang member yang meninggal/tidak dapat
bertindak. Ada dua jalur menuju sini, keduanya berujung `recovery_adjustment`
yang memindahkan saldo ke wallet-mu sebagai **recovery event visible di
directory**, bukan transfer biasa yang menyamarkan asal:

- **Jalur A** — pemilik mendaftarkanmu di `SuccessionDirective` (`succession_ref`
  di `RecoveryPolicy`). Guardian quorum + governance mengonfirmasi kejadian.
- **Jalur B** — tanpa directive: saldo `frozen`, governance root mengadjudikasi
  klaim ahli waris (sisi governance:
  [`../../20-pool/00-governance-root/50-succession-adjudication.md`](../../20-pool/00-governance-root/50-succession-adjudication.md)),
  hasilnya tetap `recovery_adjustment` ke kamu.

Bukti kematian/incapacity bersifat off-protocol (akta, keterangan resmi) dan
diverifikasi manusia — layar ini bukan tempat mengunggah "bukti mati" untuk
diverifikasi mesin, melainkan tempat kamu **menerima** hasil proses yang sudah
dijalankan guardian/governance.

## Prasyarat: wallet penerima harus ada lebih dulu

Warisan **tidak** mengoper account almarhum kepadamu — `account_id` selamanya
terikat ke master key pemiliknya
([`../../../12-wallet-creation.md`](../../../12-wallet-creation.md#pembentukan-identifier)).
Yang berpindah adalah **saldonya**, ke account milikmu sendiri. Kalau kamu belum
punya wallet di pool itu, eksekusi berhenti di `pending_beneficiary_account` dan
UI mengarahkanmu membuat wallet dulu — issuer tidak pernah menebak account tujuan:

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Klaim Suksesi                            │
├──────────────────────────────────────────────────────────┤
│  📢 Kamu ditetapkan menerima aset dari Bapak Hartono.        │
│                                                            │
│  ⚠ Kamu belum punya wallet di pool ini.                     │
│    Warisan dipindahkan ke wallet MILIKMU — bukan dengan     │
│    menyerahkan wallet almarhum. Buat wallet dulu, lalu      │
│    klaim dilanjutkan otomatis.                              │
│                                                            │
│  Status: menunggu wallet penerima                           │
│                                                            │
│                        [ Nanti ]  [ Buat Wallet Sekarang → ]│
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: kalimatnya menjelaskan **kenapa**, bukan cuma memblokir — "warisan
masuk ke wallet milikmu" adalah model mental yang harus benar sejak awal, supaya
tidak ada yang menunggu "diberi wallet almarhum" yang memang tak akan pernah
terjadi.

## Notifikasi: kamu ditetapkan sebagai penerima

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Klaim Suksesi                            │
├──────────────────────────────────────────────────────────┤
│  📢 Kamu ditetapkan menerima aset dari:                      │
│     👤 Bapak Hartono · member_41c7…                          │
│                                                            │
│  Jalur A — SuccessionDirective terdaftar                    │
│  Trigger: death (bukti off-protocol diverifikasi manusia)    │
│  Saldo yang akan dipindahkan: 12.400.000 fine mg            │
│                                                            │
│  Status: menunggu konfirmasi guardian + governance          │
│  Guardian: ●○ (1/2) · Governance: ⋯ belum                  │
│                                                            │
│                              [ Nanti ]  [ Lihat Detail → ]  │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: notifikasi menyebut jalur (A/B) secara eksplisit karena pengalaman
beneficiary berbeda — jalur A sudah "diarahkan" pemilik, jalur B menunggu
adjudikasi. Nilai fiat sengaja tidak ditonjolkan (ini aset warisan, bukan angka
belanja); toggle gram↔fiat tetap tersedia via shared component bila perlu.

## Detail klaim + cooling-off panjang

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Detail Klaim Suksesi                     │
├──────────────────────────────────────────────────────────┤
│  Dari: Bapak Hartono (member_41c7…)                         │
│  Ke wallet-mu: "Utama" (member aktif — syarat wajib ✓)       │
│                                                            │
│  Konfirmasi kejadian (death):                               │
│  ✓ Guardian Ibu Sri — dikonfirmasi                          │
│  ⋯ Guardian Pak Joko — menunggu                             │
│  ⋯ Governance root — menunggu quorum                        │
│                                                            │
│  ┌─ Cooling-off (lebih panjang dari recovery biasa) ───── ┐ │
│  │  Berakhir dalam: 12 hari 6 jam (default suksesi pool)    │ │
│  │  📢 Seluruh pool menerima notice — memberi ruang          │ │
│  │     sanggahan ahli waris lain.                           │ │
│  └────────────────────────────────────────────────────┘  │
│                                                            │
│  Setelah semua konfirmasi + cooling-off lewat, issuer        │
│  mengeksekusi recovery_adjustment ke wallet-mu.             │
│                                          [ Tutup ]          │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: cooling-off suksesi sengaja jauh lebih panjang dari recovery biasa
(hari, bukan jam) dan disertai notice pool — memberi jendela sanggahan bagi ahli
waris lain sebelum aset berpindah. UI menegaskan syarat "wallet penerima = member
aktif" karena tidak ada pewarisan ke identity anonim.

## Konfirmasi penerimaan recovery_adjustment

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Terima Warisan Aset                      │
├──────────────────────────────────────────────────────────┤
│  Semua konfirmasi terkumpul & cooling-off selesai ✓         │
│                                                            │
│  Kamu akan menerima recovery_adjustment:                    │
│  +12.400.000 fine mg  →  wallet "Utama"                     │
│  Asal: account Bapak Hartono (member_41c7…)                 │
│                                                            │
│  ⚠ Ini recovery event — terekam permanen di directory        │
│    sebagai suksesi, terlihat seluruh pool. Bukan transfer    │
│    biasa dan tidak bisa disamarkan.                         │
│                                                            │
│  ○ Aku menerima aset warisan ini                            │
│                                                            │
│                        [ Tolak Warisan ]  [ Terima → ]      │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: sesudah eksekusi, account almarhum berakhir bersaldo nol dan
binding-nya `retired`; directory menerbitkan `AccountSuccessionLink` yang
menghubungkan kedua account dua arah, jadi riwayat tetap bisa ditelusuri lintas
identitas — UI riwayat menampilkannya sebagai satu garis waktu bersambung dengan
penanda suksesi, bukan dua akun yang tak berhubungan.

Catatan UX: penerimaan tetap tindakan sadar beneficiary (checkbox + tombol),
bukan kredit diam-diam — konsisten dengan holder yang selalu sign intent
eksplisit. Opsi "Tolak Warisan" ada untuk kasus beneficiary tak mau/tak bisa
menerima; penolakan mengembalikan kasus ke governance (jalur B) alih-alih
memaksa transfer.

## Jalur B — belum ada directive, menunggu adjudikasi

```text
╭──────────────────────────────────────────────────────────╮
│ ● ● ●   DWallet — Klaim Suksesi (Adjudikasi)              │
├──────────────────────────────────────────────────────────┤
│  📢 Kamu mengajukan diri sebagai ahli waris:                 │
│     👤 Almh. Ibu Ratna · member_9d02…                        │
│                                                            │
│  Jalur B — tidak ada SuccessionDirective terdaftar          │
│  Saldo status: frozen (tidak hangus, tidak diambil pool)     │
│                                                            │
│  Governance root sedang mengadjudikasi klaim berdasarkan     │
│  bukti hukum off-protocol + pengetahuan komunitas.          │
│  Review period: sedang berjalan · lihat sisi governance      │
│                                                            │
│  ⚠ Hasil adjudikasi tetap berupa recovery_adjustment ke      │
│    member ahli waris, bukan mint/redeem baru.                │
│                                          [ Tutup ]          │
╰──────────────────────────────────────────────────────────╯
```

Catatan UX: jalur B menekankan saldo `frozen` tidak hangus dan tidak disita
otomatis (escheat ditentukan pool policy, bukan default protokol). Beneficiary
di jalur ini adalah pengklaim, bukan penerima yang sudah ditetapkan — outcome
bergantung adjudikasi governance root, dengan review period + transparansi
directory.
