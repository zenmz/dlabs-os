# Proteksi Private Key — Root Ceremony dan Hot-Key Wrapping

> Bagian dari klaster [`README.md`](README.md).

## Dua kelas key

| Kelas | Key | Penyimpanan | Penggunaan |
|---|---|---|---|
| **Cold governance** | Root share A/B/C | Offline, device/lokasi/pemegang terpisah | Genesis, signer-cert issue/revoke, root rotation, cascade-all. |
| **Hot operational** | Admin signer, reseller signer | Laptop operator, encrypted-at-rest + machine-bound | Issue/renew/migrate/revoke harian, katalog, top-up sesuai capability. |
| **Warm release** | Release signer | Build/release workstation terpisah, unlock per-release | Menandatangani PackageRelease/Withdrawal; tidak menjual lisensi. |

Root share tidak boleh dipakai untuk approve order harian.

## Koreksi KDF dari draft

Draft mengatakan "`Argon2` atau `HKDF`" sambil mengunci "tidak ada crate crypto
baru". Itu kontradiktif:

- HKDF baik untuk mengembangkan key material **berentropi tinggi**, bukan
  password manusia yang mudah ditebak;
- SHA-256/HKDF tanpa memory-hard cost membuat brute-force passphrase murah;
- crate yang ada saat ini (`sha2`, `chacha20poly1305`) tidak menyediakan
  password KDF memory-hard.

Keputusan final: tambahkan **satu** dependency audited `argon2` dan gunakan
Argon2id. Larangan dependency baru tetap berlaku untuk signature/encryption yang
sudah dipenuhi oleh primitive existing.

## Machine ID lintas OS

- macOS: `IOPlatformUUID` dari IOKit/`ioreg`.
- Windows: `MachineGuid` registry
  `HKLM\SOFTWARE\Microsoft\Cryptography`.
- Linux: `/etc/machine-id`.

Machine ID:

- bukan secret;
- tidak pernah masuk ledger/gossip/cert;
- dinormalisasi (trim, lowercase, exact platform namespace);
- hanya dipakai sebagai faktor tambahan envelope lokal.

## Envelope key file

```text
KeyEnvelope {
  format_version: 1,
  key_role: "operational-admin" | "reseller" | "release-signer" | "root-share",
  network_id,
  public_key,
  kdf: {
    algorithm: "argon2id",
    salt: 16-byte random,
    memory_kib: 65536,
    iterations: 3,
    parallelism: 1,
  },
  cipher: {
    algorithm: "xchacha20-poly1305",
    nonce: 24-byte random,
    ciphertext,
  },
}
```

Derivasi:

```text
password_input = UTF8(passphrase) || 0x00
               || UTF8(platform_namespace) || 0x00
               || UTF8(machine_id)

wrapping_key = Argon2id(password_input, salt, params, 32 bytes)
AAD = canonical(format_version, key_role, network_id, public_key, kdf params)
ciphertext = XChaCha20Poly1305(wrapping_key).encrypt(nonce, private_key, AAD)
```

Public key di luar ciphertext dipakai untuk identifikasi dan dicek ulang setelah
decrypt (derived public key harus sama).

Parameter benchmark saat first run; nilai di atas default minimum v1, bukan angka
mutlak semua mesin. Target unlock 250–750 ms di hardware minimum supported.

## Passphrase policy

- minimum 14 karakter atau 5 kata diceware;
- tidak disimpan di config/log/keychain plaintext;
- unlock hanya di memory proses, timeout idle default 15 menit;
- 5 kegagalan berturut memberi exponential local delay;
- perubahan passphrase rewrap key yang sama, tidak mengubah pubkey/cert;
- UI wajib menawarkan test-unlock sebelum operator mulai menjual.

## Boundary signing service lokal

Private key issuer tidak pernah dikirim ke browser/PHP dan daemon tidak
menyediakan endpoint `sign(arbitrary_bytes)`. Yang tersedia hanya operasi domain
ketat (`approve_order`, `renew_license`, `migrate_license`, dst.) yang membangun
payload canonical sendiri.

- endpoint privileged memakai bearer token random dari file permission ketat,
  berbeda dari endpoint P2P browser-facing/CORS;
- browser memanggil Laravel, Laravel memanggil signer service lokal;
- setiap operasi mencatat approval id, order id, payload hash, dan result hash;
- operasi high-risk (cert revoke, cascade, top-up besar) wajib passphrase ulang;
- key unlocked tetap berisiko disalahgunakan proses lokal/third-party plugin.

Karena plugin saat ini berjalan same-origin tanpa sandbox keamanan, **device
issuer adalah workstation privileged**: hanya paket trusted, patch OS aktif,
full-disk encryption, dan tidak dipakai mencoba plugin asing. Ini operational
control wajib v1, bukan asumsi bahwa JavaScript plugin saling terisolasi.

## Backup dan device replacement

Karena machine-id mengikat envelope, copy file ke mesin baru memang tidak bisa
langsung dibuka. Recovery **bukan** mem-bypass machine-id:

- **Operational/reseller/release signer**: generate key baru di mesin baru → root/admin
  menerbitkan cert baru → revoke cert lama. Histori lama tetap verify dengan cert
  lama pada waktu terbit.
- Backup key lama opsional hanya untuk forensic/read-only; tidak diperlukan untuk
  meneruskan issuance.
- **Root share**: dua tier (`RootShareEnvelope`, package `dmarket-licensing-kit`),
  selaras hot-key biasa:
  - **Tier-1 (primer, rutin)** — `generate()`/`open()`: machine-bound persis
    hot-key (`passphrase` + `machine_id` device holder). Dipakai utk SEMUA
    operasi sign sehari-hari (`governance:root:sign-share`,
    `governance:cert:sign-struct`) — holder cukup ingat passphrase, tak perlu
    recovery secret tiap kali.
  - **Tier-2 (recovery, backup fisik)** — `exportRecovery()`/
    `importFromRecovery()`: seed yang SAMA di-seal ulang ke file terpisah
    (`{holder}.recovery.json`, command `key:root:export-recovery {holder}`)
    dengan `recovery_secret` menggantikan posisi `machine_id` (jadi TANPA
    machine-binding, portable) — disimpan fisik tersegel, dipakai HANYA saat
    device Tier-1 hilang/rusak (`RootShareEnvelope::importFromRecovery()`
    mengembalikan envelope Tier-1 baru di device pengganti). Root recovery
    diuji per semester.

  (Sebelum 2026-07-30, `open()` mewajibkan `recovery_secret` di SETIAP unlock
  termasuk sign rutin — desain ini keliru, disatukan lagi jadi dua tier di
  atas karena recovery_secret yang cuma tampil sekali saat bootstrap gampang
  hilang/lupa dicatat, dan seharusnya memang bukan syarat operasi harian.)

Hot-key envelope machine-bound **tidak boleh** menjadi satu-satunya backup root.

## Root 2-of-3 ceremony

Default pemegang berbeda:

1. Root A generate key/share di device offline A.
2. Root B di device offline B.
3. Root C di device offline C.
4. Pubkey digabung menjadi RootPolicy genesis.
5. Governance payload ditukar via QR/file removable.
6. Masing-masing signer memverifikasi hash payload di layar terpisah lalu sign.
7. Aggregator hanya menggabungkan independent Ed25519 signatures; tidak pernah
   memegang private key.
8. Envelope threshold disebarkan ke mesh/build pipeline.

"Multisig" di sini array M signature independen atas payload yang sama, bukan
algoritma threshold cryptography baru.

## Distribusi pubkey operational/reseller signer via P2P (arah desain — belum diimplementasi)

> Catatan sesi 2026-07-29, dari prototipe UI "Pendaftaran Key"
> (`RootKeyRegistrationController`/`KeyRegistration.svelte`,
> `plugins/DMarketAdmin/`): panel itu SENGAJA insecure — server yang
> generate keypair operational-signer/reseller baru DAN root holder kirim
> passphrase lewat HTTP, cuma utk uji alur/UX (gerbang
> `LICENSING_INSECURE_UI_BOOTSTRAP`, default off). Desain produksi yang
> benar HARUS beda — dicatat di sini supaya tak lupa saat native UI mulai
> digarap (lihat memory `project_native-desktop-ui-future-direction`).

**Alur yang benar** (selaras prinsip "Backup dan device replacement" di atas
— key operasional/reseller memang harus digenerate di device pemiliknya,
bukan di server):

1. Calon holder (operator baru/reseller baru) generate keypair Ed25519
   **di desktop mereka sendiri** — private key TAK PERNAH meninggalkan
   mesin itu, sama pola root share (§"Root 2-of-3 ceremony" di atas), tapi
   di sini cuma satu pihak (bukan M-of-N), jadi tanpa ceremony multi-device.
2. Holder kirim **pubkey saja** (bukan private key, bukan passphrase apa
   pun) ke komputer yang memegang root ("root computer" — mesin admin yang
   menjalankan `DMarketAdmin`) lewat **`ctx.p2p.mailbox`** (channel
   generik yang sudah diimplementasikan, lihat
   [`30-p2p-mesh-fabric.md`](../30-p2p-mesh-fabric.md) §8) — protokol
   transfer baru khusus payload "permintaan registrasi key" (pubkey +
   metadata identitas holder yang diminta), BUKAN semantik baru di Rust
   kernel (`daemons/p2p/` tetap 0-domain-knowledge, aturan CLAUDE.md).
3. Root computer terima pubkey via mailbox → admin isi field cert
   (`capabilities`/`product_scope`/`quota`/dst) di UI → bangun struct cert
   dgn pubkey yang DITERIMA (bukan digenerate sendiri) → root holder tetap
   tandatangani offline (CLI, sama seperti sekarang — bagian ini TIDAK
   berubah, cuma sumber `holder_pubkey`-nya yang pindah dari "digenerate
   server" jadi "diterima dari P2P").
4. Cert jadi & di-broadcast — holder tahu cert-nya aktif lewat mailbox
   balasan atau polling ledger governance yang sama.

**Belum diimplementasikan** — butuh: (a) skema payload mailbox baru utk
"key registration request" (di level plugin DMarket, bukan kernel), (b) UI
sisi holder (kalau holder juga desktop DLabsOS — belum tentu, bisa jadi CLI
minimal dulu) utk generate+kirim pubkey, (c) **dashboard operations
tersendiri** di sisi root computer — bukan cuma form "Pendaftaran Key" yang
sekarang (submit sekali langsung proses), tapi inbox/antrean permintaan
masuk (mirip pola "local order inbox" Fase 7 — lihat
[`70-next-steps.md`](70-next-steps.md)): daftar permintaan key registration
yang menunggu, identitas/metadata holder pengirim, tombol terima/tolak, baru
setelah diterima field cert diisi & masuk ceremony (evolusi
`KeyRegistration.svelte`: `holder_pubkey` terisi dari item inbox yang
dipilih, bukan digenerate server). Root holder passphrase tetap SENGAJA
belum diselesaikan di sini — itu menunggu native UI non-browser (di luar
lingkup catatan ini).

> **Catatan sesi 2026-07-29 (lanjutan):** dashboard operations di atas akan
> mendarat sebagai **plugin baru `DMarketOps`** — bukan evolusi in-place
> `DMarketKeyRegistration`/`KeyRegistration.svelte` seperti tersirat di
> paragraf sebelumnya.
>
> **Update 2026-08-11:** `DMarketKeyRegistration` akhirnya DIHAPUS, bukan
> sekadar didampingi — `DMarketOps` mengambil alih ketiga cert type dan
> menjadi satu-satunya jalur UI penerbitan cert. Nama plugin/komponen yang
> disebut di catatan bertanggal ini sudah tak ada di kode; yang tetap
> berlaku adalah arah desainnya (pubkey dikirim, bukan seed digenerate
> server). Lihat baris "⌁ Antrean cert tunggal" di
> [`60-decision-register.md`](60-decision-register.md). Skala pertama TETAP prototipe (satu mesin/root, sign
> tetap dieksekusi browser/server, level sama seperti
> `DMarketKeyRegistration` sekarang) — yang berubah cuma transport
> *request*-nya: pubkey+metadata holder dikirim lewat `ctx.p2p.mailbox`,
> menggantikan asumsi "satu browser/sesi yang sama" yang implisit di
> prototipe hari ini. Lapisan "benar-benar aman" (root holder di device
> terpisah, sign CLI-offline) tetap jadi hardening terpisah berikutnya,
> tidak berubah dari yang sudah dicatat di atas. Lihat juga
> [`70-next-steps.md`](70-next-steps.md) Fase 7, bullet "key registration
> inbox".

## Upgrade path (setelah v1)

- macOS Keychain/Secure Enclave untuk non-exportable operational key;
- Windows CNG/TPM 2.0;
- hardware token FIDO2/PIV;
- OS keyring untuk cache wrapping key;
- dedicated signing companion/air-gap UX.

Semua itu platform-specific dan sengaja bukan blocker v1.
