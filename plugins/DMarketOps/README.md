# DMarket Ops

Antrean *signing-request* cert: **Ajukan** (siapkan key pemohon + simpan
request, tanpa menyentuh root sama sekali) → **Antrean** (tinjau, isi root
signer, terbitkan). Lihat
[`45-key-protection.md`](../../docs/10-planning/50-dmarket/45-key-protection.md)§"Distribusi
pubkey operational/reseller signer via P2P" dan
[`70-next-steps.md`](../../docs/10-planning/50-dmarket/70-next-steps.md)
Fase 7.

## Tiga cert type, satu antrean

Sejak 2026-08-11 antrean ini melayani **operational-signer, reseller, dan
release-signer** — menggantikan plugin pendaftaran key full-atomic
(`DMarketKeyRegistration`) yang dihapus. Alur atomiknya (satu submit menerima
passphrase root lalu menandatangani struct + wrapper sekaligus) tidak
dipertahankan; yang tersisa hanya bentuk dua-fase di sini.

Request bisa masuk dari dua arah:

- **Form plugin ini** (mode `passphrase`) — key digenerate & dibungkus di sini,
  lalu pubkey-nya diantre.
- **Plugin pemilik key** lewat `SigningRequestQueue` (mode `holder_pubkey`) —
  `DMarketReseller` dan `DMarketReleasePublishing` punya tombol "Ajukan Cert"
  sendiri yang menyiapkan key di vault-nya masing-masing lalu memanggil antrean
  ini langsung. **Bukan** lewat HTTP internal: panggilan HTTP dari dalam PHP
  menabrak CSRF/`Sec-Fetch-Site` dan kehilangan transaksi.

Kontraknya (`DLabs\DMarketLicensingKit\Issuance\SigningRequestQueue`) tinggal di
kit, implementasinya (`Services/EloquentSigningRequestQueue`) milik plugin ini —
pemanggil memeriksa `app()->bound(...)` dulu supaya tetap jalan kalau plugin ini
tak terpasang.

## v1: lokal, disiapkan untuk P2P

Belum ada P2P di sini — semua request `source=local`. Pemisahan "ajukan" vs
"terbitkan" jadi 2 endpoint sengaja: P2P nanti tinggal jadi *cara lain* mengisi
tabel `dmarket_ops_signing_requests` (`source=p2p`, `holder_pubkey` asli dari
pengirim) tanpa mengubah fase "terbitkan" sama sekali.

## Sengaja insecure (masih), tapi hanya di satu sisi

Gerbang env `LICENSING_INSECURE_UI_BOOTSTRAP` menjaga fase **"terbitkan"**:
root private key lewat browser/server saat Root Council menandatangani. Itu
keputusan sadar untuk v1 (skala prototipe), bukan regresi baru.

Fase **"ajukan"** tidak insecure: ia tak menyentuh root sama sekali, dan key
yang dihasilkan dibungkus Argon2id + XChaCha20-Poly1305 + machine-id lewat
`HotKeyVault` — skema produksi yang sudah ada.

## Reuse

9-langkah ceremony (unlock share → keypair → struct → sign-struct →
aggregate-struct → draft AuthorityEvent → sign wrapper → aggregate wrapper →
publish) hidup di `DLabs\DMarketLicensingKit\Issuance\CertIssuanceCeremony`.

Validasi & pembentukan field per cert type ada di
`DLabs\DMarketLicensingKit\Issuance\CertFieldSpec` — satu rumusan dipakai
plugin ini maupun plugin pemilik key, supaya "reseller wajib punya
`allowed_kinds`" tak ditulis di dua tempat yang bisa berbeda diam-diam.

Pemetaan cert_type → direktori & role vault ada di
`DLabs\DMarketLicensingKit\KeyVault\Support\CertVaultRole`. Bukan kerapian
belaka: `destroy()` dulu meng-hardcode `operational-signer/`, sehingga
membatalkan request reseller akan menghapus envelope cert operational senama.

## Struktur

```
plugins/DMarketOps/
├── manifest.json
├── README.md
├── routes.php
├── DMarketOpsServiceProvider.php
├── Models/SigningRequest.php
├── Services/EloquentSigningRequestQueue.php
├── database/migrations/
└── Http/Controllers/DMarketOpsController.php

plugins/DMarketOps/frontend/
├── main.js
├── context.js
├── App.svelte
├── store/ops.svelte.js
├── lib/{stages,status}.js
└── components/{RequestForm,RequestQueue,RequestDetail,CapabilityPicker,
                StepIdentity,StepAuthority,StepResellerTerms,StepPassphrase}.svelte
```
