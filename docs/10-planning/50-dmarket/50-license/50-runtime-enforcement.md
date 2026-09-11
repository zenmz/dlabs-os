# Runtime Enforcement — Kernel `ctx.license`, Manifest Gating, dan Trial

> Bagian dari klaster [`README.md`](../README.md). Lisensi yang valid harus
> benar-benar dipakai runtime; sekadar badge di DMarket bukan enforcement.

> **Koreksi (2026-07-28, slice backend Fase 5):** dokumen ini awalnya
> mendesain verifier lokal sebagai **daemon Rust dengan HTTP API sendiri**
> (bagian "API lokal daemon" di bawah). Ini bertentangan dgn "Rust 100%
> kernel-owned, nol pekerjaan Rust untuk DMarket" (`60-decision-register.md`)
> dan seluruh pola Fase 0-4 (verifikasi murni PHP, Rust tetap blind kernel).
> **Verifier final = `App\Licensing\Runtime\LicenseService` (PHP, core) di
> atas `LicenseStore\EntitlementCacheRecord` yang sudah ada** — bukan HTTP
> API baru di `daemons/p2p/`. Diagram "Komponen" & bagian "API lokal daemon"
> di bawah dibiarkan sbg jejak desain awal, tapi baca sbg **usang** utk
> bagian daemon-HTTP-nya; detail implementasi nyata di
> [`../../00-reference/60-licensing.md`](../../../00-reference/60-licensing.md)
> §"Isi (Fase 5 — Runtime Enforcement backend)". Bagian lain dokumen ini
> (`ctx.license` API shape, manifest extension, loader/backend gating
> pattern, trial, subscription time) **tetap berlaku** sbg desain target —
> belum diimplementasikan slice ini, itu next-step.

## Komponen

```mermaid
flowchart LR
    P2P["p2pd License Verifier<br/>forest + cert + cache"]
    PHP["Laravel LicenseService<br/>local daemon client"]
    JS["Kernel license client<br/>ctx.license"]
    Loader["Plugin/Widget Loader"]
    Route["Backend Middleware"]
    UI["DMarket License Center"]

    P2P --> PHP
    P2P --> JS
    JS --> Loader
    PHP --> Route
    P2P --> UI
```

Verifier Rust dipilih sebagai sumber keputusan lokal karena:

- private/public key primitive dan DocStore sudah ada di daemon;
- satu implementasi canonical verification menghindari drift JS/PHP/Rust;
- frontend/backend hanya mengonsumsi decision + proof summary.

## API lokal daemon (rencana)

```text
GET  /licenses
GET  /licenses/{product_id}
POST /licenses/import
POST /licenses/verify-bundle
GET  /licenses/freshness
GET  /licenses/forks
```

Response entitlement:

```text
{
  product_id,
  status: "active" | "expired" | "revoked" | "missing"
        | "stale" | "quarantined" | "forked",
  kind,
  license_id,
  bound_node_pubkey,
  effective_expiry,
  issuer,
  verified_at,
  last_mesh_sync_at,
  reason_code,
}
```

## `ctx.license`

Kernel menyuntikkan ke plugin/widget:

```js
ctx.license.status(productId)
ctx.license.require(productId, { allowTrial: true })
ctx.license.onChange(productId, callback)
ctx.license.openMarket(productId)
```

`require()` mengembalikan decision object; bukan boolean mentah agar UI dapat
menjelaskan expired/revoked/offline/stale.

## Manifest extension

Plugin:

```json
{
  "slug": "example",
  "license": {
    "product_id": "plugin:example",
    "required": true,
    "trial": { "days": 14 }
  }
}
```

Widget sama, di `widgets/{Nama}/frontend/manifest.json`.

Field opsional; paket existing tanpa `license` tetap free. Product id wajib
cocok signed ProductDefinition. Packager/test harus menolak duplicate product id.

## Loader gating

Sebelum `loadPlugin()` / `loadWidget()` mengimpor bundle premium:

1. query local entitlement;
2. jika active/trial → mount;
3. jika missing/expired/revoked → mount core-owned LicenseGate screen, bukan
   source plugin;
4. tombol membuka DMarket pada product id terkait.

Ini mengurangi accidental bypass, tapi **bukan satu-satunya gate**.

## Backend gating

Premium route/action yang mengubah data atau menjalankan daemon WAJIB memakai
middleware/service check:

```text
RequireLicense("plugin:{slug}")
```

Laravel `LicenseService` query daemon localhost dan cache singkat. Bila daemon
mati/status unknown, fail-closed untuk aksi premium; health/recovery/DMarket
routes tetap tersedia.

Plugin code juga boleh memeriksa entitlement untuk feature-tier, tetapi
middleware core tetap boundary authoritative.

## Lisensi core dan bootstrap

Core tak boleh mengunci user keluar total karena DMarket/verifier justru diperlukan
untuk recovery. Tanpa lisensi core:

- desktop masuk **trial/restricted shell**;
- DMarket, DSystem license settings, P2P sync, import bundle, backup/restore,
  dan diagnosa tetap tersedia;
- premium plugin/widget tidak dibuka kecuali punya entitlement sendiri dan
  policy mengizinkan (default: core entitlement juga required);
- setelah trial habis, data user tidak dihapus — hanya operasi premium dikunci.

## Trial

Trial record lokal:

```text
TrialRecord {
  product_id,
  node_pubkey,
  started_at,
  last_seen_wall_clock,
  monotonic_elapsed_checkpoint,
  local_signature_by_node,
}
```

- Trial core default 14 hari; paket dapat menentukan 0–30 hari.
- Clock rollback besar memicu status `clock-suspicious`; trial dapat fail-closed.
- Reinstall/node identity baru dapat mereset trial — diterima sebagai batas DRM
  lunak v1, sama seperti user root dapat patch verifier.
- Error verifier tidak otomatis memulai trial baru.

## Subscription time

Tanpa server waktu pusat, verifier memakai:

1. UTC wall clock lokal;
2. max `issued_at` valid yang pernah dilihat;
3. `last_seen_wall_clock` tersimpan;
4. monotonic clock selama proses hidup.

Jika jam mundur melewati toleransi 5 menit dari high-water mark, status menjadi
`clock-suspicious`. User diminta memperbaiki jam/sync mesh. Ini deterrence dan
diagnostik, bukan trusted-time guarantee.

## Cache dan offline

- Verified bundle disimpan lokal; verifikasi fitur tidak membutuhkan vendor online.
- Lifetime active yang pernah verified boleh jalan offline dengan indikator
  freshness; revocation memang eventual.
- Subscription hanya jalan sampai local effective expiry.
- `last_mesh_sync_at` terlihat di UI.
- Aksi issuance privileged membutuhkan chain/governance freshness default ≤24 jam
  dan no fork/gap; buyer runtime tidak memakai syarat 24 jam ini.

## Integrasi source loader

Lisensi runtime dan source loader berbeda:

- `ctx.license`/middleware = policy entitlement;
- [`.dlabs/php-source-loader/`](../../../../.dlabs/php-source-loader/README.md) = mengurangi pembacaan/
  redistribusi source PHP premium.

Loader tidak boleh menyimpan satu global decrypt key yang otomatis diberikan
hanya karena client-side boolean license; integrasi key delivery perlu desain
terpisah setelah verifier v1 stabil.
