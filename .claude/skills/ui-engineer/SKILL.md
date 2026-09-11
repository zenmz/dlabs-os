---
name: ui-engineer
description: Membangun dan mengubah tampilan di DLabsOS — baik halaman admin (Blade + Tailwind + Alpine) maupun shell/plugin personal workspace di /workspace (Svelte, glassmorphism). Gunakan skill ini setiap kali user minta bikin/ubah halaman, komponen, window, styling, warna, layout, atau apa pun yang berhubungan dengan tampilan visual di project ini — bahkan kalau user cuma bilang "perbaiki tampilannya" atau "kok kurang enak dilihat" tanpa menyebut kata "UI" secara eksplisit.
---

# UI Engineer — DLabsOS

Project ini punya **dua sistem UI yang berbeda dan sengaja dipisah** — jangan campur pola keduanya. Sebelum menyentuh kode, tentukan dulu kamu ada di sistem yang mana.

## 1. Tentukan sistem mana dulu

| Ciri tugas | Sistem | Lokasi kode |
|---|---|---|
| Halaman admin server (Nginx, Supervisor, Health, Projects, dashboard utama, dll) | **Blade + Tailwind + Alpine.js** | `resources/views/**/*.blade.php`, `resources/js/app.js` |
| Window/plugin di dalam `/workspace` (shell, dock, DTabula, dll) | **Svelte** | `resources/js/kernel/`, `plugins/{Nama}/frontend/` |

Kalau tidak yakin tugasnya masuk yang mana, cek dulu apakah user menyebut "workspace", "plugin", "window", atau nama plugin tertentu (DTabula dkk) → berarti sistem Svelte. Kalau menyebut halaman admin yang sudah ada (Nginx, Supervisor, dst) → sistem Blade lama, **jangan** ditulis ulang pakai Svelte.

Detail arsitektur lengkap kedua sistem ada di [`../../../docs/00-reference/50-workspace/README.md`](../../../docs/00-reference/50-workspace/README.md) (Svelte) dan [`../../../docs/00-reference/10-structure.md`](../../../docs/00-reference/10-structure.md) (Blade).

## 2. Desain: glassmorphism sudah jadi bahasa visual project ini

Sejak 2026-07-14, project ini pakai gaya glass ala macOS/Windows terbaru — bukan flat design biasa. Token/pattern yang **sudah ada dan harus dipakai ulang**, jangan reinvent:

```css
/* Pola glass standar (lihat resources/css/app.css & resources/js/shell/*.svelte) */
background: rgb(255 255 255 / 0.5);      /* 0.45–0.6 tergantung layer */
backdrop-filter: blur(16px) saturate(180%);   /* 16px untuk kartu, 20px untuk header/window/dock */
-webkit-backdrop-filter: blur(16px) saturate(180%);
border: 1px solid rgb(255 255 255 / 0.4);     /* atau /0.5 untuk elemen lebih menonjol */
border-radius: 1rem;   /* rounded-2xl / 1rem-1.25rem, BUKAN rounded-lg biasa */
```

Background halaman pakai radial-gradient pastel lembut (lihat `body` selector di `resources/css/app.css`) — jangan pakai `bg-slate-100` polos lagi untuk permukaan baru.

Untuk **halaman admin (Blade/Tailwind)**: styling didefinisikan sebagai semantic class di `resources/css/app.css` (`@layer components`) — pakai class yang sudah ada (`.panel`, `.tile`, `.stat-card`, `.btn-*`, `.status-pill`, dll), **jangan** tulis utility Tailwind mentah bertumpuk di Blade kalau sudah ada semantic class yang cocok. Kalau butuh varian baru, tambahkan di `app.css` sebagai class baru mengikuti pola penamaan yang ada, bukan inline style.

Untuk **Svelte (workspace/plugin)**: styling ditulis di `<style>` block scoped per komponen (lihat `Window.svelte`, `Shell.svelte`, `App.svelte` di plugin DTabula sebagai referensi pola). Warna & radius glass tetap konsisten dengan tabel di atas supaya semua window terasa satu keluarga visual.

## 3. Komponen reusable — cek dulu sebelum bikin baru

Blade: `resources/views/components/*.blade.php` (panel, tile, status-dot, status-pill, data-table, page-header, breadcrumb, dll — 16 komponen). Rakit dari sini dulu sebelum menulis markup baru dari nol.

Svelte shell: `resources/js/shell/Window.svelte` sudah menyediakan frame window (drag, resize, minimize, traffic-light dots) — plugin baru tidak perlu bikin window frame sendiri, cukup isi `App.svelte`-nya.

## 4. Setelah mengubah tampilan — WAJIB verifikasi visual

Kode yang "kelihatan benar" saat dibaca sering kali berantakan saat dirender (terutama efek blur/transparansi yang sensitif terhadap layer di belakangnya, atau drag/resize yang butuh interaksi nyata untuk ketahuan bug-nya). Gunakan skill **qa-verification-engineer** untuk menjalankan app dan mengambil screenshot sebelum melaporkan pekerjaan selesai — jangan cuma bilang "sudah saya perbaiki" berdasarkan membaca kode saja.
