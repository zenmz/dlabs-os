# Pembuatan Wallet DWallet — Alur Teknis Lengkap

> Bagian dari klaster [`README.md`](README.md). Prasyarat:
> [`10-identity-and-trust-net.md`](10-identity-and-trust-net.md).

## Hasil akhir proses

Membuat wallet bukan sekadar generate key. Wallet baru dianggap aktif hanya jika
lima hal selesai:

1. private key dibuat lokal dan terenkripsi;
2. account terikat ke member TrustNet;
3. introducer/issuer menyetujui binding;
4. account genesis tercatat di pool ledger;
5. directory dan checkpoint awal berhasil diverifikasi wallet.

Wallet yang baru dibuat memiliki saldo nol. Mint/transfer masuk adalah proses
terpisah.

## Komponen key

V1 membuat tiga signing key Ed25519 yang terpisah:

| Key | Fungsi | Penyimpanan |
|---|---|---|
| `master_key` | Menetapkan account dan mengotorisasi spend-key rotation. | Jarang digunakan; encrypted vault/backup. |
| `spend_key` | Menandatangani transaction intent harian. | Device aktif, encrypted/hardware-backed bila tersedia. |
| `recovery_key` | Bagian recovery quorum bila device/master key bermasalah. | Device/guardian berbeda dari spend key. |

Transport identity iroh **tidak** dipakai sebagai salah satu key di atas.

## Pembentukan identifier

```text
account_id = sha256(
  "dlabsos-dwallet-account-v1" || wallet_master_pubkey
)
```

Domain prefix wajib agar hash key DWallet tidak dapat disalahartikan sebagai
identifier dari protokol lain.

**Relasi ini invariant mutlak, dicek selamanya — bukan cuma saat pembuatan.**
Tidak ada satu pun jalur di DWallet yang membuat `account_id` menunjuk
`wallet_master_pubkey` berbeda dari yang menghasilkannya: bukan rotasi key
(yang berganti `active_spend_pubkey`, bukan master), bukan recovery, bukan
warisan. Karena itu **pewarisan memakai account baru milik ahli waris** dan
memindahkan saldo, bukan mengoper account almarhum — lihat
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#member-meninggaltidak-dapat-bertindak)
dan aturan validasi #18 di
[`30-asset-chain-schema.md`](30-asset-chain-schema.md#validasi-minimum-node).
Konsekuensinya: mengganti `master_key` berarti account baru, dan itu memang
maksudnya — `account_id` adalah nama untuk satu master key, bukan nama untuk
satu orang.

## Langkah teknis

### 1. Pilih pool dan member

User membuka DWallet → **Buat Wallet** → memilih network pool. Aplikasi mengambil
`PoolGenesis`, issuer certificate, TrustDirectory checkpoint, `asset_spec` pool
itu, dan fee policy. Satu pool = satu `asset_spec` (lihat definisi pool di
[`28-pool-boundary.md`](28-pool-boundary.md#definisi)); komunitas yang menawarkan
gold **dan** silver menjalankan dua pool terpisah, jadi wallet dibuat per pool. User harus sudah punya `MembershipCert`; jika belum, proses masuk
TrustNet dijalankan lebih dulu. Membership memuat `member_identity_pubkey`, dan
user harus membuktikan penguasaan `member_identity_key` saat registrasi wallet.

### 2. Generate entropy dan key lokal

Daemon/wallet service:

1. meminta entropy dari OS CSPRNG;
2. membuat `master_key`, `spend_key`, dan `recovery_key` independen;
3. menghitung `account_id`;
4. tidak pernah mengirim private key ke issuer atau peer.

### 3. Enkripsi key bundle

```text
WalletKeyBundle {
  schema_version,
  account_id,
  master_private_key,
  spend_private_key,
  recovery_private_key?,
  key_version,
  created_at
}
```

Bundle dienkripsi menggunakan:

- preferred: OS secure storage/Secure Enclave/TPM;
- fallback: Argon2id(passphrase, random salt) → encryption key →
  XChaCha20-Poly1305;
- file ditulis atomic (`.tmp` lalu rename);
- plaintext key di-zeroize dari memory sejauh runtime memungkinkan.

### App unlock (2026-07-27)

Enkripsi key bundle di atas melindungi key **at-rest** (file dicuri), tapi
tidak menahan akses casual saat device dalam keadaan menyala dan dipinjam/
tertinggal sebentar. Wajib ada lapisan terpisah: app tidak menampilkan
layar utama wallet (saldo, tombol transfer, dst) sebelum holder melewati
**app unlock**, independen dari passphrase enkripsi bundle:

- PIN aplikasi, atau biometric OS-level (Face ID/Touch ID/fingerprint) —
  pool memilih minimum yang diwajibkan sebagai `policy parameter`.
- **Auto-lock**: app kembali ke `locked` setelah idle timeout atau saat
  aplikasi masuk background — nilai timeout adalah `policy parameter`
  (lihat [`60-open-questions.md`](60-open-questions.md#b-default-prototype)).
- **Lockout**: N percobaan PIN gagal berturut-turut memicu cooldown yang
  meningkat (bukan wipe data). DWallet sengaja tidak memilih wipe-after-N-
  attempts seperti sebagian wallet crypto murni, karena recovery quorum
  ([`55-governance-recovery-operations.md`](55-governance-recovery-operations.md))
  sudah jadi fallback resmi — wipe agresif cuma menambah risiko kehilangan
  akses tanpa menaikkan keamanan riil di sini.

```mermaid
stateDiagram-v2
    [*] --> locked
    locked --> unlocked: PIN/biometric benar
    unlocked --> locked: idle timeout / app background / lock manual
    locked --> lockout: gagal N kali berturut-turut
    lockout --> locked: cooldown selesai
```

**Residual risk.** PIN/biometric app-level bergantung pada kekuatan
implementasi OS itu sendiri (mis. biometric spoofing, OS lock screen yang
sudah dibobol) — DWallet tidak bisa memperkuat primitif OS, cuma mewajibkan
pemakaiannya sebagai syarat sebelum akses wallet. Ini juga tidak melindungi
dari device yang sudah root/jailbreak, di mana app sandbox itu sendiri
tidak lagi dapat dipercaya.

### Second-factor device untuk transaksi besar (2026-07-27)

App unlock di atas dan enkripsi key bundle sama-sama tidak menutup satu
celah spesifik yang sudah diakui di
[`15-threat-model.md`](15-threat-model.md#ancaman-dan-mitigasi) baris
"Wallet key theft": *"malware pada unlocked device masih dapat meminta
signature di bawah limit."* Untuk transaksi **di atas** threshold amount
(`policy parameter`), DWallet mewajibkan tanda tangan kedua dari device
terpisah yang terdaftar sebelumnya:

```text
SecondFactorDevice {
  device_id,
  account_id,
  public_key,             // keypair digenerate lokal di device kedua, private key tak pernah keluar
  registered_at,
  registration_signature  // ditandatangani spend_key holder saat pendaftaran
}
```

```text
ChallengeQrPayload {
  intent_ref,
  challenge,               // hash(intent, nonce)
  summary_amount,
  summary_destination,
  summary_fee
}
```

```text
SecondFactorSignature {
  device_id,
  challenge,
  signature               // signature device kedua atas challenge
}
```

**Model asymmetric, bukan shared-secret ala token bank.** Device kedua
menyimpan keypair sendiri yang tidak pernah meninggalkan device itu;
verifier (issuer) cuma perlu `public_key` yang didaftarkan sekali di awal
(`registration_signature` oleh `spend_key` holder yang sudah aktif). Tidak
ada secret hidup yang perlu dijaga di sisi issuer/wallet service — beda
dari token HOTP/TOTP bank yang mensyaratkan shared-secret tersimpan di
kedua sisi. Ini konsisten dengan pola signature-based yang sudah dipakai
di seluruh DWallet (`spend_key`, quorum cert, dst).

Challenge dan response ditransport lewat **QR code** (bukan diketik
manual) — signature/derivasinya lebih panjang dari kode OTP bank, QR
menghindari human error transkripsi.

**Dua opsi device kedua**, pola sama dengan §Enkripsi key bundle
(preferred/fallback):

- **Baseline**: device kedua yang sudah dimiliki (HP/tablet lama) dalam
  airplane mode, menjalankan app second-factor terpisah — nol biaya
  tambahan, tapi air-gap-nya bergantung disiplin user tetap offline
  (radio device itu tetap ada secara fisik).
- **Upgrade opsional**: hardware dedicated tanpa radio (WiFi/BT/NFC) sama
  sekali — jaminan air-gap secara hardware, bukan disiplin user.

```mermaid
sequenceDiagram
    actor H as Holder
    participant A as Device A (online)
    participant B as Device B (offline)
    participant I as Issuer

    H->>A: Buat transfer di atas threshold
    A->>A: Susun TransactionIntent (belum final)
    A->>A: Hitung challenge = hash(intent, nonce)
    A->>H: Tampilkan ChallengeQrPayload (challenge + ringkasan tx)
    H->>B: Scan QR pakai Device B
    B->>H: Tampilkan ringkasan (jumlah, tujuan, fee)
    H->>H: Cocokkan ringkasan Device A vs Device B
    H->>B: Tekan Setuju
    B->>B: Sign challenge (private key tak pernah keluar)
    B->>H: Tampilkan QR response (SecondFactorSignature)
    H->>A: Scan QR response pakai Device A
    A->>A: Lampirkan SecondFactorSignature ke TransactionIntent
    A->>I: Kirim TransactionIntent (2 signature: spend_key + second-factor)
    I->>I: Verifikasi kedua signature
    I-->>A: Commit / tolak
```

**Poin verifikasi anti-tipu.** Holder wajib mencocokkan
`summary_amount`/`summary_destination` yang tampil di Device B dengan yang
di Device A sebelum menekan Setuju — ini menutup skenario malware di
Device A diam-diam mengubah tujuan transfer setelah holder mengira sudah
approve isi yang benar.

**Residual risk.** (a) Kalau **kedua** device dicuri bersamaan dalam
keadaan unlocked, second factor tidak menolong — ini melindungi dari
kompromi satu device, bukan dua sekaligus. (b) Device kedua opsi baseline
bisa online lagi kapan pun (radio-nya tetap ada); air-gap di situ murni
disiplin user, bukan jaminan hardware — hanya opsi hardware dedicated yang
memberi jaminan itu.

### Kanal notifikasi independen (2026-07-27)

`SecondFactorDevice` di atas menutup celah malware meminta signature untuk
transaksi besar, tapi holder juga perlu tahu **saat** hal-hal sensitif
terjadi — bukan cuma diminta approve. `HolderNoticeChannel` mendaftarkan
tujuan notifikasi yang independen dari Device A (device utama yang
berpotensi kena malware):

```text
HolderNoticeChannel {
  channel_id,
  account_id,
  channel_type,          // push_second_factor_device | email | sms
  destination_ref,
  registered_at,
  registration_signature // spend_key holder saat pendaftaran
}
```

Default terkuat: memakai `SecondFactorDevice` yang sudah terdaftar sebagai
target push — device itu sudah terbukti terpisah/offline. Email/SMS jadi
fallback kalau holder belum mendaftarkan second-factor device.

Event yang memicu notice: `TransactionHold` dibuat
([`35-transaction-protocol.md`](35-transaction-protocol.md#anomaly-detection-dan-delay-window-2026-07-27)),
`SecondFactorSignature` diminta, app-unlock masuk `lockout`
([`12-wallet-creation.md`](12-wallet-creation.md#app-unlock-2026-07-27)),
`HolderFreezeRequest` diproses
([`32-wallet-mechanism.md`](32-wallet-mechanism.md#self-service-freeze-2026-07-27)),
dan **(2026-07-29) `key_rotate`/penerbitan `WalletBindingCert` versi baru**
(termasuk yang berasal dari `recovery_adjustment` — lihat
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#member-meninggaltidak-dapat-bertindak)) —
operasi paling kuat (mengganti kendali spend key) tidak boleh luput dari
daftar ini; tanpa itu device-takeover lewat recovery package yang dicuri
(§Backup dan restore di bawah) berjalan senyap ke holder korban.

**Residual risk.** Kalau holder tidak pernah mendaftarkan kanal ini, notice
degradasi jadi tidak ada — ini opt-in di v1 (butuh device kedua yang belum
tentu semua holder punya), bukan syarat wajib aktivasi wallet. Untuk
`HolderFreezeRequest` inisiasi guardian (bukan holder sendiri), lihat
syarat tambahan di
[§Self-service freeze](32-wallet-mechanism.md#self-service-freeze-2026-07-27) —
freeze sepihak guardian hanya diizinkan kalau kanal ini terdaftar, supaya
"wajib memicu notice" tidak bersandar objek yang boleh tak eksis.

### Integritas kode plugin (2026-07-27)

Seluruh mekanisme di atas (app unlock, second-factor device, notice, dsb)
mengasumsikan **device** yang berpotensi kena malware. Ada jalur yang belum
tertutup: plugin DWallet **itu sendiri** (open-source, dipasang lewat
`plugin:install`) yang dipatch/diganti setelah terpasang, atau distribusi
awalnya sudah tercemar sebelum sampai ke holder. `PluginIntegrityManifest`
menutup jalur pertama — pola setara *remote code attestation* (WhatsApp
Code Verify, Play Integrity, App Attest) diterapkan ke DWallet:

```text
PluginIntegrityManifest {
  manifest_id,
  plugin_slug,             // "dwallet"
  version,
  plugin_bundle_hash,      // hash kanonik build resmi versi ini
  published_at,
  publisher_signature      // DLabs, pola sama dengan AssetSpec/DlabsFeePolicy
}
```

Manifest dipublikasikan DLabs tiap rilis versi baru — registry kanonik
signed+versioned, pola identik
[`AssetSpec`](25-physical-verification.md#assetspec--registry-kanonik-dlabs)
dan
[`DlabsFeePolicy`](40-network-and-issuer-fees.md#dlabsfeepolicy--publikasi-dan-wewenang) —
bukan self-declare oleh masing-masing instalasi. Saat runtime, wallet
plugin menghitung hash bundle-nya sendiri dan melampirkannya sebagai
`plugin_integrity_ref` pada setiap `TransactionIntent` — issuer menolak
intent yang hash-nya tidak cocok manifest resmi (lihat
[`35-transaction-protocol.md`](35-transaction-protocol.md#validasi-issuer)).

**Bukan pengganti** second-factor/app-unlock — ini lapisan tambahan yang
bekerja di titik berbeda: kode yang menghasilkan signature, bukan device
yang menjalankannya.

**Residual risk.** (a) Tidak menutup attacker yang tidak mengubah kode
sama sekali tapi mengendalikan input/output di sekitarnya (OS-level
automation/keylogger) — kode aslinya tetap valid, cuma didikte dari luar.
(b) Kalau distribusi resmi **itu sendiri** yang tercemar (build pipeline
atau signing key DLabs bocor), mekanisme ini justru meloloskannya karena
hash-nya "resmi" — sama seperti keterbatasan self-attested Root CA yang
sudah dicatat di
[`55-governance-recovery-operations.md`](55-governance-recovery-operations.md#kontinuitas-root-ca-dan-governance-root).
(c) **Reproducible build** — supaya siapa pun bisa verifikasi
`plugin_bundle_hash` cocok source publik, bukan cuma percaya klaim DLabs —
belum ada; ini open question terpisah
([`60-open-questions.md`](60-open-questions.md#a-keputusan-yang-sudah-dikunci)),
bukan diselesaikan di sini karena itu proyek build-tooling tersendiri.

### 4. Bentuk `WalletRegistrationRequest`

```text
WalletRegistrationRequest {
  request_id,
  pool_id,
  member_id,
  account_id,
  wallet_master_pubkey,
  active_spend_pubkey,
  recovery_policy,
  transport_endpoint_ids[],
  wallet_label,
  created_at,
  master_signature,
  member_signature
}
```

`member_signature` dibuat oleh `member_identity_key` untuk menyatakan account
memang milik member itu. `master_signature` membuktikan requester menguasai key
account baru.

### 5. Endorsement TrustNet

- Default wallet pertama member: 2 introducer yang sama dengan membership atau
  2 member aktif lain menandatangani binding.
- Wallet tambahan member yang sudah aktif: cukup member signature + issuer
  approval; seluruh pool tetap melihat wallet tambahan itu.
- Introducer hanya menjamin mapping identity, bukan menjamin saldo atau seluruh
  tindakan masa depan member.

### 6. Validasi issuer

Issuer memeriksa:

- membership aktif;
- account id cocok dengan master pubkey — cek ini **tidak pernah dilonggarkan**
  untuk alasan apa pun (recovery, warisan, rotasi), lihat §Pembentukan identifier;
- proof-of-possession signature valid;
- spend key belum dipakai account lain;
- label dan endpoint valid;
- recovery policy memenuhi minimum pool;
- endorsement cukup;
- request id belum pernah diproses.

### 7. Terbitkan binding dan account genesis

Issuer secara atomic:

1. menandatangani `WalletBindingCert`;
2. append `account_open` ke PoolLedger dengan `account_seq: 0`;
3. menulis directory binding event;
4. mengembalikan `WalletActivationReceipt`.

```text
WalletActivationReceipt {
  account_id,
  member_id,
  binding_cert_ref,
  account_open_tx_ref,
  directory_checkpoint_ref,
  pool_checkpoint_ref,
  issuer_signature
}
```

### 8. Aktivasi lokal

Wallet memverifikasi seluruh signature/checkpoint, menyimpan public metadata,
dan baru mengubah status:

```text
local_only -> pending_trust -> pending_issuer -> active_zero_balance
```

Ack network/relay tanpa activation receipt tidak cukup.

## Backup dan restore

Saat aktivasi, UI wajib menawarkan encrypted recovery package dan meminta user
melakukan **test restore** sebelum menandai backup valid. Backup minimal memuat
master/recovery material, pool id, account id, dan binding references—bukan
balance sebagai sumber kebenaran.

Restore pada device baru:

1. import/decrypt recovery package;
2. generate spend key baru;
3. sign `key_rotate` dengan master/recovery quorum;
4. issuer menerbitkan binding version baru;
5. TrustDirectory menyebarkan device/key baru;
6. spend key lama retired.

## Error dan idempotensi

- Retry memakai `request_id` sama.
- Jika issuer sudah memproses request, kembalikan receipt lama.
- Jika local key berhasil dibuat tetapi registration gagal, wallet tetap
  `local_only`; user dapat retry atau menghapus bundle setelah backup decision.
- Account id tidak boleh diregenerate diam-diam karena akan membuat wallet lain.
- Partial write antara binding dan `account_open` dilarang; keduanya satu
  issuer transaction.

## API konseptual

```text
POST /dwallet/pools/{pool}/membership/request
POST /dwallet/wallets/registration
GET  /dwallet/wallets/registration/{request_id}
POST /dwallet/wallets/{account_id}/rotate-key
GET  /dwallet/directory/accounts/{account_id}
GET  /dwallet/wallets/{account_id}/activation-receipt
```

Browser/plugin memanggil daemon/backend lokal; private key signing tetap terjadi
di wallet service lokal, bukan controller issuer.
