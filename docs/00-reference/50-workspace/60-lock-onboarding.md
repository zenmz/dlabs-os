# Lock Screen & Welcome Wizard

> Bagian dari [Workspace & Sistem Plugin](README.md). Ditambahkan 2026-07-19.

Dua gerbang layar penuh yang membungkus desktop sebelum tampil: **Welcome Wizard** (onboarding first-run) dan **Lock Screen** (kunci PIN). Keduanya komponen kernel (`resources/js/kernel/desktop/`), bukan plugin/widget — mereka menutupi seluruh desktop, jadi tak cocok sebagai surface di dalam desktop yang sudah ter-boot.

## Kejujuran keamanan (penting)

Lock screen di sini adalah **kunci layar UX ala macOS, BUKAN auth sungguhan**. Workspace bind `127.0.0.1:5758` (single-user, tanpa middleware auth — lihat [arsitektur](../00-architecture.md)). Hash PIN mencegah membuka desktop lewat browser, TAPI siapa pun yang bisa buka terminal / membaca `database/database.sqlite` di mesin ini tetap bisa lewat. **API tidak digating middleware** — hanya `verify` yang di-throttle. Ini gerbang privasi/kenyamanan, bukan tembok keamanan. Keputusan sadar (opsi "UX lock", bukan "auth sungguhan").

## Gerbang render (`Desktop.svelte`)

Boot state di-inline ke shell oleh `DesktopController@index` → `window.__DLABS_BOOT__` (`{ onboarded, lockEnabled, idleMinutes, pinLength, displayName }`) **sebelum** Svelte fetch apa pun — supaya gerbang tahu kondisi tanpa flash desktop di belakang wizard/lock. Urutan gerbang:

```
{#if !$onboarded}   <WelcomeWizard/>
{:else if $locked}  <LockScreen/>
{:else}             <div class="desktop">…</div>
```

Desktop **tak di-boot** (fetch `/api/plugins`, mount widget/background) sampai `onboarded && !locked` — privasi (konten tak load di belakang lock) + hemat. Sekali boot, tak diulang.

## State (`Setting` key-value)

Semua disimpan di tabel `settings` (`App\Models\Setting`, value cast array). Ditulis lazy/on-demand:

| Key | Isi | Ditulis oleh |
|---|---|---|
| `lock_pin` | `{ hash, length }` — hash bcrypt + panjang PIN (untuk jumlah kotak lock screen) | `LockService::setPin` |
| `lock_idle_minutes` | int menit idle → auto-lock (0 = mati) | `LockService::setIdleMinutes` |
| `onboarding_completed` | `true` setelah wizard selesai | `OnboardingController` |
| `user_display_name` | nama tampilan (lock screen + sapaan) | wizard / onboarding |
| `workspace_name` | nama workspace (opsional) | wizard |

## Backend

- **`App\Services\LockService`** — logika PIN bersama (isEnabled/setPin/verify/disable/pinLength/idleMinutes). Dipakai `LockController` & `OnboardingController`. Hash bcrypt via `Hash`.
- **`LockController`** (`Workspace/`) — status/setPin/verify/disablePin/updateIdle. Hash **tak pernah** dikirim ke client. `verify` di-throttle (`throttle:8,1`) menahan brute-force PIN pendek. Ubah/matikan PIN wajib sertakan PIN lama yang benar.
- **`OnboardingController`** (`Workspace/`) — `complete()` menyimpan nama + PIN opsional lalu set `onboarding_completed=true`. Idempotent. Tema/background di-set frontend via endpoint prefs yang sudah ada (tak diduplikasi).

## Frontend

- **`lockStore.js`** — `locked`/`pinEnabled`/`idleMinutes`/`pinLength`/`displayName` (init dari boot). Mulai **terkunci** tiap fresh page-load bila PIN aktif (analogi macOS reboot → login). Idle auto-lock: timer reset pada aktivitas pointer/keyboard, tak di-arm saat sudah terkunci.
- **`onboardingStore.js`** — `onboarded` + `completeOnboarding()`.
- **`LockScreen.svelte`** — ala macOS Sonoma: jam besar top-center (`--dlabsos-fs-display`), blok user (`Avatar` + nama + `PinInput masked`) di bawah-tengah, wallpaper (reuse `backgroundStore`) dim+blur, shake saat salah + fade unlock (GSAP via `@dlabsos/shared/motion`).
- **`WelcomeWizard.svelte`** — meniru **macOS Setup Assistant** sungguhan di atas latar **iconic DLabsOS** (`BrandBackdrop` — aurora brand biru+hijau, warna dari mark logo; parallax mouse). Intro "Hello": **logo `DlabsLogo`** (theme-aware) + sapaan besar ganti bahasa (SVG stroke GSAP) + auto-showcase tema light↔dark (~3.5s). Langkah setup mengikut pola macOS: **full-screen (tanpa kartu/tanpa stepper angka)**, tiap langkah = ikon glyph brand (Lucide, di lingkaran biru lembut) + judul besar terpusat + deskripsi + kolom field terpusat; **Continue di tengah bawah**, **chevron "Kembali" pojok kiri-atas**, **transisi slide+fade** antar langkah (arah maju/mundur, hormati reduced-motion). Langkah: Nama (`user`) → PIN opsional (`lock`) → Tampilan/tema (`palette`). Logo & backdrop = komponen `@dlabsos/ui` reusable (`DlabsLogo`/`BrandBackdrop`).
- **`LockSettingsDialog.svelte`** — set/ubah/matikan PIN + idle, dibuka dari context menu desktop ("Pengaturan PIN…"). Context menu juga punya "Kunci" (muncul hanya bila PIN aktif).

## Rute (`routes/desktop.php`, grup `api.`, CSRF-exempt)

| Route | Fungsi |
|---|---|
| `GET /api/lock/status` | `{ enabled, idleMinutes, length }` — hash tak pernah bocor. |
| `PUT /api/lock/pin` | Set/ubah PIN (4–6 digit; ubah wajib `current`). |
| `DELETE /api/lock/pin` | Matikan PIN (wajib `current`). |
| `PUT /api/lock/idle` | Set idle auto-lock (menit, 0–120). |
| `POST /api/lock/verify` | Verifikasi PIN → `{ ok }`. **Di-throttle `throttle:8,1`.** |
| `POST /api/onboarding/complete` | Simpan nama + PIN opsional, tandai onboarding selesai. |

Tes: `tests/Feature/LockTest.php`, `tests/Feature/OnboardingTest.php`.
