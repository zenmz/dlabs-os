# Rantai kepercayaan, proteksi kunci, dan threat model


## Rantai trust — root council, operational signer, reseller, license

Rantai `Root → Operational/Reseller/Release` mengikat vertikal lisensi dan badge
penjual terverifikasi — itu saja. Listing marketplace berdiri di atas identitas
endpoint P2P penjual sendiri, tanpa cert dan tanpa jalur ke root; rantai ini tak
boleh diperluas untuk menggerbangi siapa yang boleh berjualan.

### Kenapa bukan root tunggal hangat

Satu root CA private key hangat di laptop pemilik nyaman,
tetapi satu kehilangan laptop/keylogger/ransomware dapat menerbitkan reseller
unlimited, mencabut semua lisensi, atau memalsukan governance history. Machine-id
+ passphrase hanya memperlambat pencurian file; ia tidak melindungi saat mesin
operasional sudah dikuasai attacker.

Karena itu:

- **Root council**: 2-of-3 (default v1) key terpisah, dingin/offline, hanya untuk
  governance jarang: genesis, menerbitkan/cabut signer cert, root rotation.
- **Operational admin signer**: key hangat machine-bound di laptop admin,
  menerima `OperationalSignerCert` dari root. Ia melayani approve harian tanpa
  root ceremony.
- **Reseller signer**: key hangat machine-bound, menerima `ResellerCert` terbatas.
- **Release signer**: key terpisah dari penjualan, menerima `ReleaseSignerCert`;
  hanya menandatangani metadata artifact publisher.

Root DMarket ini **bukan** `ca.key` membership komunitas P2P yang sudah ada.
Membership CA menentukan peer/komunitas mana yang dipercaya untuk transport;
RootPolicy DMarket menentukan siapa yang boleh menerbitkan entitlement dan
release. Menggunakan key sama untuk dua domain DILARANG.

### Diagram trust

```mermaid
graph TD
    R1["Root share A"]
    R2["Root share B"]
    R3["Root share C"]
    RP["RootPolicy<br/>threshold 2-of-3<br/>root keys baked in build"]
    OP["OperationalSignerCert<br/>capabilities + validity"]
    RC["ResellerCert<br/>product scope + quota + validity"]
    L1["License event by operational signer"]
    L2["License event by reseller"]

    R1 --> RP
    R2 --> RP
    R3 --> RP
    RP -->|2 signatures| OP
    RP -->|2 signatures| RC
    OP --> L1
    RC --> L2
```

### RootPolicy (di-bake ke build)

```text
RootPolicy {
  schema_version,
  network_id,               // "dlabsos-production-v1"
  epoch,                    // mulai 1; naik saat rotasi root
  root_keys: [{key_id, pubkey}],
  threshold: 2,
  valid_from,
  valid_until | null,
}
```

Yang di-bake bukan satu pubkey, tetapi `RootPolicy` genesis. Rotasi dilakukan
dengan `RootRotation` yang:

1. menunjuk hash policy lama;
2. memuat policy baru/epoch+1;
3. ditandatangani threshold root lama **dan** threshold root baru;
4. disebarkan di ledger governance well-known.

Dual-sign mencegah attacker yang cuma menguasai policy lama mengganti root ke
key miliknya tanpa persetujuan root baru.

### OperationalSignerCert

```text
OperationalSignerCert {
  cert_id,
  holder_pubkey,
  capabilities: [                          // subset kosakata kanonik di bawah
    "license.issue", "license.renew", "license.migrate",
    "license.revoke", "license.revoke.any",
    "catalog.publish", "reseller.topup", "reseller.revoke",
    "reseller.revoke.cascade"
  ],
  product_scope: ["*"],
  quota: null,               // null = unlimited, hanya operational admin
  not_before,
  not_after,
  root_epoch,
  root_signatures: [Signature; threshold],
}
```

Operational signer **bukan root**. Kalau key laptop harian bocor, root council
dapat mencabut cert itu dan menerbitkan pengganti tanpa mengganti trust anchor di
semua build. Cert operasional biasa **tidak** perlu memuat seluruh capability;
contoh di atas adalah cert "full-admin". Capability yang tidak ada di cert
**DILARANG** dipakai — verifier menolak event/authority yang meminta capability
di luar cert issuer-nya.

### Kosakata capability (kanonik)

Semua dokumen memakai string capability berikut, tidak boleh ada varian lain.
Verifier menolak action yang capability-nya tidak terdaftar di cert holder.

| Capability | Makna | Pemegang default |
|---|---|---|
| `license.issue` | Terbitkan entitlement baru (konsumsi 1 kuota bila reseller). | operational, reseller |
| `license.renew` | Perpanjang subscription existing (tanpa kuota). | operational, reseller (scope-nya) |
| `license.migrate` | Pindah binding device (tanpa kuota). | operational, reseller (lisensi sendiri) |
| `license.revoke` | Revoke **lisensi yang diterbitkan holder itu sendiri**. | operational, reseller |
| `license.revoke.any` | Revoke lisensi issuer **mana pun**. | operational admin only |
| `catalog.publish` | Publish ProductDefinition, TermsDocument, BootstrapDirectory, VendorOffer admin. | operational admin |
| `reseller.issue` | Terbitkan `ResellerCert` baru. | root council; **default TIDAK** didelegasikan ke operational (lihat bawah) |
| `reseller.topup` | Terbitkan `QuotaTopup`. | root council; operational bila cert memberi |
| `reseller.revoke` | Revoke `ResellerCert` (cert-only, **non-cascade**). | root council, operational |
| `reseller.revoke.cascade` | `CascadeRevoke` mode `from_issue_counter`/product-scoped. | root council; operational bila cert eksplisit memberi |
| `package.release` | Tandatangani `PackageRelease`/`PackageWithdrawal`. | release signer only |

Aturan normatif tambahan:

- **Cascade mode `all`** ([`20-license-chain.md`](20-license-chain.md)) **tidak diwakili
  string capability apa pun** — ia hanya sah bila envelope membawa threshold root
  signatures. Tidak ada cert operasional yang dapat memberi kemampuan ini; ini
  disengaja agar "cabut semua descendants" tetap keputusan root council.
- `reseller.issue` didelegasikan hanya bila root cert operational eksplisit
  memuatnya; default v1 **tidak**, supaya penambahan reseller baru tetap
  keputusan root council.
- `license.revoke` vs `license.revoke.any`: reseller/operator biasa hanya bisa
  mencabut lisensi yang chain issuer-nya milik mereka sendiri; mencabut lisensi
  issuer lain butuh `license.revoke.any` (operational admin).

### ResellerCert

Detail kuota dan policy ada di [`20-license-chain.md`](20-license-chain.md).
Secara trust, cert reseller wajib:

- threshold-signed root council (penerbitan awal), atau operational signer hanya
  bila root cert-nya punya capability khusus `reseller.issue` (default v1:
  **tidak**, supaya reseller baru tetap keputusan root council);
- membawa holder pubkey, scope produk, kind, max subscription term, quota,
  validity, dan root epoch;
- punya `cert_id` stabil sehingga top-up/revoke tidak ambigu saat key yang sama
  pernah mendapat beberapa cert.

### ReleaseSignerCert

```text
ReleaseSignerCert {
  cert_id,
  holder_pubkey,
  product_scope,
  capabilities: ["package.release"],
  not_before,
  not_after,
  root_epoch,
  root_signatures: [Signature; threshold],
}
```

Release signer tidak dapat issue license/top-up/revoke. Operational/reseller
signer tidak dapat menandatangani package release. Pemisahan ini mencegah
compromise laptop penjualan menjadi supply-chain compromise.

### SignerEndpointBinding — jembatan signer key ke P2P node

Key issuer sengaja **berbeda** dari identity transport iroh dan key enkripsi
X25519. Karena itu buyer tidak boleh menganggap `reseller_pubkey` dapat di-dial
sebagai endpoint P2P. Seller mempublikasikan binding:

```text
SignerEndpointBinding {
  binding_id,
  signer_cert_id,
  signer_pubkey,
  endpoint_id,                  // iroh identity yang dapat di-dial
  encryption_pubkey,            // X25519 mailbox
  binding_sequence,
  not_before,
  not_after,
  signature_by_signer_key,
  signature_by_endpoint_key,    // opsional, TIDAK diverifikasi — lihat catatan di bawah
}
```

Hanya `signature_by_signer_key` yang diverifikasi (`isFullyValid()`). Dua
signature (signer key + endpoint key) ditolak: private key iroh cuma hidup di
daemon Rust dan tak ada jalur runtime bagi PHP menghasilkan signature itu —
memaksanya berarti menyentuh kernel P2P (kernel wajib buta-domain) atau membuka
API arbitrary-sign di daemon (ditolak threat model di bawah).

Kepemilikan `endpoint_id` tetap terbukti **secara operasional**, bukan lagi
kriptografis di objek binding: order gagal terkirim/di-dial kalau endpoint_id
palsu (buyer benar-benar mencoba mailbox ke sana), jadi bukan celah baru — cuma
memindahkan bukti kepemilikan dari "signature di objek" ke "endpoint benar-benar
bisa dihubungi". Precedent sama sudah dipakai `BuyerReplyAddress` (order protocol)
yang tidak pernah mewajibkan signature endpoint-key. `signature_by_endpoint_key`
tetap ada di skema (opsional, `null` default) murni untuk kompatibilitas wire —
kalau operator menyiapkannya lewat tooling terpisah, disimpan tapi tak
memengaruhi hasil verifikasi.

Offer/order menunjuk `binding_id`/hash, bukan merutekan lewat signer pubkey.
Rotasi endpoint membuat binding baru; cert issuer tak perlu diterbitkan ulang
selama signer key tetap.

### Verifikasi reverse chain

Untuk event lisensi:

1. canonicalize payload dan verify signature event terhadap `issuer_pubkey`;
2. resolve `issuer_cert_id`;
3. verify threshold root signatures pada cert issuer terhadap RootPolicy epoch;
4. cek cert valid pada `event.issued_at`, capability sesuai action, scope produk,
   max term, dan status revoke cert;
5. cek event masuk chain issuer yang kontinu dan tidak fork;
6. cek aturan kuota/lifecycle;
7. materialize effective entitlement.

`issued_at` bukan sumber waktu yang dipercaya sendirian: kontinuitas chain +
sequence mencegah backdating event baru ke posisi lama tanpa fork. Node tetap
memakai waktu lokal untuk expiry subscription (batas DRM lunak, lihat threat model).

### Domain separation

Setiap signature memakai bytes:

```text
"DLABSOS-DMARKET-V1\0" || object_type || "\0" || canonical_payload
```

Signature cert tidak dapat direplay sebagai signature event; signature katalog
tidak dapat direplay sebagai license issue.

## Proteksi Private Key — Root Ceremony dan Hot-Key Wrapping


### Dua kelas key

| Kelas | Key | Penyimpanan | Penggunaan |
|---|---|---|---|
| **Cold governance** | Root share A/B/C | Offline, device/lokasi/pemegang terpisah | Genesis, signer-cert issue/revoke, root rotation, cascade-all. |
| **Hot operational** | Admin signer, reseller signer | Laptop operator, encrypted-at-rest + machine-bound | Issue/renew/migrate/revoke harian, katalog, top-up sesuai capability. |
| **Warm release** | Release signer | Build/release workstation terpisah, unlock per-release | Menandatangani PackageRelease/Withdrawal; tidak menjual lisensi. |

Root share tidak boleh dipakai untuk approve order harian.

### KDF: Argon2id, bukan HKDF/SHA

Wrapping berbasis passphrase memakai Argon2id, bukan HKDF/SHA:

- HKDF baik untuk mengembangkan key material **berentropi tinggi**, bukan
  password manusia yang mudah ditebak;
- SHA-256/HKDF tanpa memory-hard cost membuat brute-force passphrase murah;
- crate yang ada saat ini (`sha2`, `chacha20poly1305`) tidak menyediakan
  password KDF memory-hard.

Keputusan final: tambahkan **satu** dependency audited `argon2` dan gunakan
Argon2id. Larangan dependency baru tetap berlaku untuk signature/encryption yang
sudah dipenuhi oleh primitive existing.

### Machine ID lintas OS

- macOS: `IOPlatformUUID` dari IOKit/`ioreg`.
- Windows: `MachineGuid` registry
  `HKLM\SOFTWARE\Microsoft\Cryptography`.
- Linux: `/etc/machine-id`.

Machine ID:

- bukan secret;
- tidak pernah masuk ledger/gossip/cert;
- dinormalisasi (trim, lowercase, exact platform namespace);
- hanya dipakai sebagai faktor tambahan envelope lokal.

### Envelope key file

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

### Passphrase policy

- minimum 14 karakter atau 5 kata diceware;
- tidak disimpan di config/log/keychain plaintext;
- unlock hanya di memory proses, timeout idle default 15 menit;
- 5 kegagalan berturut memberi exponential local delay;
- perubahan passphrase rewrap key yang sama, tidak mengubah pubkey/cert;
- UI wajib menawarkan test-unlock sebelum operator mulai menjual.

### Boundary signing service lokal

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

### Backup dan device replacement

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

Hot-key envelope machine-bound **tidak boleh** menjadi satu-satunya backup root.

### Root 2-of-3 ceremony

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

### Distribusi pubkey operational/reseller signer (arah desain, belum diimplementasi)

Kunci operasional/reseller digenerate **di device pemiliknya**, bukan di server:

1. Calon holder membangkitkan keypair Ed25519 di mesinnya sendiri; private key
   tak pernah meninggalkan mesin itu.
2. Holder mengirim **pubkey + metadata identitas saja** ke mesin root lewat
   `ctx.p2p.mailbox` — payload permintaan registrasi key di level paket
   DMarketOps, bukan semantik baru di kernel Rust.
3. Mesin root menerima permintaan itu sebagai antrean (inbox: terima/tolak),
   mengisi field cert (`capabilities`/`product_scope`/`quota`), lalu root holder
   menandatangani. Yang berubah dari prototipe hanya sumber `holder_pubkey` —
   diterima lewat mailbox, bukan dibangkitkan server.
4. Cert di-broadcast; holder mengetahui cert-nya aktif lewat balasan mailbox atau
   ledger governance yang sama.

Yang belum ada: skema payload mailbox untuk permintaan registrasi, UI sisi holder,
dan antrean permintaan di sisi mesin root. Root holder yang benar-benar terpisah
(sign CLI offline di device lain) adalah hardening berikutnya, bukan bagian dari
skala pertama.

### Upgrade path (setelah v1)

- macOS Keychain/Secure Enclave untuk non-exportable operational key;
- Windows CNG/TPM 2.0;
- hardware token FIDO2/PIV;
- OS keyring untuk cache wrapping key;
- dedicated signing companion/air-gap UX.

Semua itu platform-specific dan sengaja bukan blocker v1.

## Threat model lisensi


### Aset yang dilindungi

- root shares dan operational/reseller private keys;
- hak menerbitkan, memperpanjang, memigrasi, dan mencabut lisensi;
- kuota serta scope produk reseller;
- binding license→device;
- histori event lisensi dan status revoke;
- privasi order/bukti pembayaran.

### Matriks ancaman

| Ancaman | Dampak | Mitigasi v1 | Risiko sisa |
|---|---|---|---|
| File key reseller dicuri | Lisensi palsu diterbitkan | Argon2id+machine-id AEAD wrap, quota, sequence/fork detect, revoke cert | Full machine compromise dapat membaca machine-id & menangkap passphrase. |
| Laptop admin dikuasai | Issue/revoke skala besar | Admin key bukan root; cert dapat dicabut root council; monitoring volume | Kerusakan sebelum revoke menyebar tetap mungkin. |
| Satu root share hilang | Governance terganggu | 2-of-3, backup+restore drill | Hilang 2 share = recovery luar protokol/build baru. |
| Dua root share berkolusi | Ambil alih governance | Pemisahan pemegang/device/lokasi + ceremony log | Threshold compromise tetap fatal; tak bisa dihapus dengan software. |
| Reseller menerbitkan paralel dari key hasil copy | Double sequence/fork | Chain per issuer + duplicate sequence = fork evidence, suspend cert | Sebelum node melihat kedua cabang, masing-masing cabang bisa tampak valid sementara. |
| Reseller melewati kuota pada partition | Oversell | Fail-closed kalau chain issuer tidak punya contiguous head/freshness; quota per cert | Offline verifier yang benar-benar terisolasi tak tahu cabang lain. |
| CRDT overwrite event | Histori hilang | Content-addressed immutable keys, bukan `block:{index}` shared | DoS storage masih mungkin. |
| Replay event/cert dari network lain | Entitlement palsu | `network_id`, object type, root epoch, domain separation | — |
| Buyer copy file lisensi ke device lain | Pembajakan | Binding ke iroh node pubkey; verifier bandingkan identity lokal | Attacker root bisa patch verifier/binary. |
| Signer pubkey disangka endpoint P2P | Order dial ke pihak salah/tak bisa dienkripsi | `SignerEndpointBinding` (signature signer key saja) mengikat signer ke iroh endpoint + X25519 key; kepemilikan endpoint dibuktikan operasional (order gagal dial kalau endpoint palsu) | Binding stale perlu rotasi/publish baru; endpoint_id palsu baru ketahuan saat order benar-benar dicoba dial, bukan saat binding diverifikasi. |
| Plugin lokal malicious memanggil signer | Issue/revoke tanpa niat operator | No arbitrary-sign API, token channel non-CORS via Laravel, domain validation, re-auth high-risk, issuer workstation trusted-only | Same-origin plugin tanpa sandbox + key unlocked tetap risiko; device issuer harus hardened. |
| Buyer ubah jam sistem | Subscription tak expired | Last-seen signed-event time + monotonic rollback warning; optional freshness requirement | Offline-first berarti tak ada trusted server time; bypass tetap mungkin. |
| Buyer reinstall | Lisensi "hilang" | Flow migrate manual dengan bukti order/license lama | Butuh admin/reseller reachable pada akhirnya. |
| Fake revoke disebarkan peer | Fitur terkunci | Verify signature/capability; invalid event ditolak | Flood invalid event = DoS. |
| Root/issuer key rotation membatalkan histori | Semua lisensi mati | Cert dicek terhadap epoch saat event diterbitkan; rotation chain mempertahankan epoch lama | Implementasi time/epoch bug berbahaya, wajib test vector. |
| Order/bukti transfer bocor ke mesh | Data pribadi bocor | Order direct/relay encrypted; ledger hanya hash referensi opsional | Proxy tetap melihat metadata sender→recipient seperti relay v1. |
| Vendor mengaku order belum dibayar | Sengketa bisnis | Log lokal + order id + payment reference hash | Sistem bukan escrow; tak menyelesaikan sengketa fiat. |
| Malicious plugin bypass UI gating | Fitur premium gratis | Kernel verifier/API + optional server-side capability gate | Source tersedia + attacker root tetap bisa patch. |
| Rollback ledger ke snapshot lama | Revoke hilang | Simpan highest verified heads/checkpoints; rollback alarm; gossip catch-up | Restore backup lama saat offline bisa tampak valid sampai sync. |

### Fail-closed vs fail-open

| Operasi | Saat state stale/ambigu | Alasan |
|---|---|---|
| Membuka fitur lifetime yang sebelumnya verified | **Grace local** dengan indikator stale | Offline-first; expiry tidak relevan, revoke eventual memang diterima. |
| Membuka subscription | Grace terbatas hanya bila local expiry belum lewat | Menghindari false lock saat mesh sementara mati. |
| Issue/renew/migrate/top-up/revoke | **Fail-closed** | Aksi mengubah hak; butuh head issuer/governance kontinu dan tidak fork. |
| Import cert/event baru | Simpan sebagai quarantined, jangan aktifkan | Boleh menunggu missing parent/cert/checkpoint. |
| Unknown schema/root epoch | **Fail-closed** | Downgrade/confusion risk. |

### Bukan target keamanan v1

- mencegah owner device mem-patch binary/verifier;
- mendeteksi debugger, VM, cloning disk penuh, atau emulasi machine-id;
- menyembunyikan fakta bahwa dua node bertransaksi (metadata relay);
- memastikan jam UTC terpercaya tanpa konektivitas;
- menyelesaikan chargeback/refund/perselisihan pembayaran;
- mencegah owner device memakai lisensi yang sudah dicabut sebelum ia melihat event revoke.
