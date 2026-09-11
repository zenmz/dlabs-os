---
name: qa-verification-engineer
description: Menjalankan dan menguji perubahan UI/plugin di DLabsOS secara nyata di browser (dev server + Playwright/browser automation) sebelum melaporkan pekerjaan selesai — mencakup start dev server, buka halaman, klik/drag/interaksi, screenshot, cek console error, dan bersih-bersih setelahnya. WAJIB dipakai setiap kali ada perubahan visual, komponen Svelte baru, plugin workspace baru, atau perilaku interaktif (drag, resize, minimize, form submit) — jangan menyimpulkan "sudah berfungsi" hanya dari membaca kode, karena efek CSS (blur/transparansi/layout) dan interaksi (drag, event bubbling) sering kelihatan benar di kode tapi salah saat benar-benar dijalankan.
---

# QA / Verification Engineer — DLabsOS

Prinsip inti: **kode yang terlihat benar belum tentu berperilaku benar setelah dirender di browser.** Skill ini adalah checklist konkret untuk memverifikasi perubahan UI/plugin di project ini secara nyata, bukan sekadar membaca ulang diff.

## Kapan skill ini wajib dipakai

- Habis mengubah styling (Blade+Tailwind atau Svelte) — terutama efek `backdrop-filter`/transparansi yang sensitif terhadap layer di belakangnya.
- Habis membuat/mengubah plugin workspace baru.
- Habis mengubah logic interaktif: drag, resize, minimize/restore, klik tombol dengan state, form submit.
- User minta "cek", "verifikasi", "pastikan jalan", "coba dulu" — atau kamu baru saja mengklaim sesuatu "sudah berfungsi" tapi belum pernah benar-benar dijalankan.

## Langkah baku

### 1. Nyalakan dev server (background, jangan blocking)

```bash
(php artisan serve --port=8123 > /tmp/artisan-serve.log 2>&1 &) && \
(npm run dev > /tmp/vite-dev.log 2>&1 &) && \
sleep 3 && curl -s -o /dev/null -w "%{http_code}\n" http://127.0.0.1:8123/
```

Cek `/tmp/vite-dev.log` kalau ada warning/error compile (mis. Svelte a11y warning itu tidak fatal, tapi error compile beneran akan bikin halaman blank).

### 2. Load tool browser automation

Kalau tool `mcp__claude-in-chrome__*` atau `mcp__plugin_playwright_playwright__*` belum ter-load, pakai `ToolSearch` dulu (`select:nama_tool1,nama_tool2,...` dalam SATU panggilan, jangan satu-satu). Kalau `claude-in-chrome` gagal connect ("extension not connected"), langsung fallback ke Playwright — jangan buang waktu retry berkali-kali.

### 3. Navigate → interaksi → screenshot

- `browser_navigate` ke route yang relevan (`http://127.0.0.1:8123/workspace` untuk shell/plugin, atau route admin lain).
- Untuk klik elemen: `browser_click` butuh `target` berupa **CSS selector** (mis. `button.workspace-dock-icon:has-text("🗄️")`), BUKAN format `ref=xxx` dari accessibility snapshot — itu bukan selector engine yang valid di tool ini.
- Untuk drag/resize yang butuh event pointer beruntun (mousedown→mousemove→mouseup), `browser_click` biasa tidak cukup — pakai `browser_evaluate` untuk dispatch `PointerEvent` (`pointerdown`, `pointermove`, `pointerup`) langsung ke elemen, baca posisi akhir dari `getBoundingClientRect()`/`getAttribute('style')` untuk verifikasi.
- Ambil screenshot dengan `browser_take_screenshot` (`filename` relatif, tersimpan di `.playwright-mcp/` atau root repo tergantung tool) lalu **Read** file gambarnya untuk benar-benar melihat hasilnya — jangan asumsikan dari kode.
- Cek `browser_console_messages` (level `error`) setelah setiap interaksi penting — error JS sering tidak kelihatan dari screenshot tapi menandakan komponen gagal mount/render.

### 4. Kalau hasil terlihat aneh — jangan buru-buru simpulkan bug

Reload halaman dulu (state lama di `localStorage`/dari test sebelumnya bisa bikin hasil membingungkan — pernah kejadian window "hilang" padahal itu cuma window lama yang ke-drag keluar viewport dari test sebelumnya). Isolasi ulang dengan langkah bersih: navigate fresh → satu aksi → screenshot → baru simpulkan.

### 5. Bersih-bersih sebelum selesai

```bash
rm -f *.png && rm -rf .playwright-mcp
pkill -f "vite" 2>/dev/null; pkill -f "artisan serve" 2>/dev/null
```

Jangan biarkan file screenshot sementara ke-commit atau dev server tetap jalan di background setelah verifikasi selesai.

## Ringkas hasil ke user, bukan proses mentahnya

User tidak perlu melihat tiap tool call — laporkan dalam 1-2 kalimat apa yang diverifikasi dan hasilnya (mis. "resize berhasil dari 420×280 ke 520×340, drag berpindah sesuai delta, tombol close membersihkan instance plugin dengan benar"), bukan transkrip semua langkah di atas.
