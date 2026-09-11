# Rantai Trust — Root Council, Operational Signer, Reseller, License

> Bagian dari klaster [`README.md`](README.md).
>
> **Batas rantai ini (2026-08-06).** Rantai `Root → Operational/Reseller/Release`
> mengikat **vertikal lisensi** dan **verified badge penjual**
> ([`52-marketplace/20-verified-badge.md`](52-marketplace/20-verified-badge.md)) —
> itu saja. Listing marketplace berdiri di atas **identitas endpoint P2P penjual
> sendiri**, tanpa cert dan tanpa jalur ke root; verifikasinya cuma "signature
> cocok dengan endpoint penerbit". Jangan memperluas rantai ini untuk menggerbangi
> siapa yang boleh berjualan — itu keputusan yang sudah ditolak eksplisit
> ([`02-ecosystem-concept.md`](02-ecosystem-concept.md) §2).

## Kenapa root tunggal hangat dibatalkan

Draft awal memakai satu root CA private key hangat di laptop pemilik. Itu nyaman,
tetapi satu kehilangan laptop/keylogger/ransomware dapat menerbitkan reseller
unlimited, mencabut semua lisensi, atau memalsukan governance history. Machine-id
+ passphrase hanya memperlambat pencurian file; ia tidak melindungi saat mesin
operasional sudah dikuasai attacker.

Keputusan final:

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

## Diagram trust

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

## RootPolicy (di-bake ke build)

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

## OperationalSignerCert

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

## Kosakata capability (kanonik)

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

- **Cascade mode `all`** (§[`25`](50-license/20-reseller-delegation.md)) **tidak diwakili
  string capability apa pun** — ia hanya sah bila envelope membawa threshold root
  signatures. Tidak ada cert operasional yang dapat memberi kemampuan ini; ini
  disengaja agar "cabut semua descendants" tetap keputusan root council.
- `reseller.issue` didelegasikan hanya bila root cert operational eksplisit
  memuatnya; default v1 **tidak**, supaya penambahan reseller baru tetap
  keputusan root council.
- `license.revoke` vs `license.revoke.any`: reseller/operator biasa hanya bisa
  mencabut lisensi yang chain issuer-nya milik mereka sendiri; mencabut lisensi
  issuer lain butuh `license.revoke.any` (operational admin).

## ResellerCert

Detail kuota dan policy ada di [`20-reseller-delegation.md`](50-license/20-reseller-delegation.md).
Secara trust, cert reseller wajib:

- threshold-signed root council (penerbitan awal), atau operational signer hanya
  bila root cert-nya punya capability khusus `reseller.issue` (default v1:
  **tidak**, supaya reseller baru tetap keputusan root council);
- membawa holder pubkey, scope produk, kind, max subscription term, quota,
  validity, dan root epoch;
- punya `cert_id` stabil sehingga top-up/revoke tidak ambigu saat key yang sama
  pernah mendapat beberapa cert.

## ReleaseSignerCert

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

## SignerEndpointBinding — jembatan signer key ke P2P node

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

**KEPUTUSAN (2026-07-30, user, opsi (a))** — hanya `signature_by_signer_key`
yang diverifikasi (`isFullyValid()`). Draft awal mewajibkan dua signature
(signer key + endpoint key) supaya kedua pihak sama-sama menyetujui binding,
tapi private key iroh cuma hidup di daemon Rust dan tak ada jalur runtime utk
PHP menghasilkan signature itu — memaksanya berarti menyentuh kernel P2P
(dilarang, kernel harus buta-domain) atau membuka API arbitrary-sign di daemon
(ditolak threat-model, lihat `15-threat-model.md`). Opsi (b) yang dipertimbangkan
(izinkan daemon menandatangani payload terbatas via kernel) DITOLAK karena tetap
menyentuh Rust dan menyerempet larangan arbitrary-sign.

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

## Verifikasi reverse chain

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

## Domain separation

Setiap signature memakai bytes:

```text
"DLABSOS-DMARKET-V1\0" || object_type || "\0" || canonical_payload
```

Signature cert tidak dapat direplay sebagai signature event; signature katalog
tidak dapat direplay sebagai license issue.
