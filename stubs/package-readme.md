# {Plugin|Widget}: {Nama} (`{slug}`)

{Satu-dua kalimat: apa fungsi paket ini bagi user.} README ini = **dokumen paket** (ikut
`{plugin|widget}:pack`, berdiri sendiri saat di-share). Untuk *cara kerja sistem
{plugin|widget} secara umum* (kontrak mount/unmount atau mountSurface, `ctx`, lifecycle
pack/install) lihat kontrak platform:
[`docs/00-reference/50-workspace/{10-plugins|20-widgets}.md`](../../docs/00-reference/50-workspace/10-plugins.md) — **jangan diduplikasi di sini**.

> Kernel docs TIDAK mengenumerasi paket konkret — katalog = filesystem manifest + README paket
> ini (aturan: `docs/00-naming-convention.md`). Jadi semua detail isi paket tinggal di sini.

## Peta paket

| Folder | Isi |
|---|---|
| akar paket | Backend Laravel datar + `manifest.json` (+ `{Nama}ServiceProvider` kalau ada backend) |
| `frontend/` | Frontend Svelte (kontrak `mount`/`unmount` atau `mountSurface`/`unmountSurface`) |
| `Tests/` (opsional) | Test PHP paket — dijalankan host lewat `composer test` |
| `{paket}/daemon/{slugDaemon}/` (opsional) | Source daemon kalau paket punya blok `"daemon"` di manifest |

## Backend

{Ringkas ServiceProvider, routes, controllers, models, migrations, services. Hapus section ini
kalau paket frontend-only.}

## Frontend

{Ringkas entry `main.js` + komponen utama.}

## MCP tools (opsional)

{Daftar tool yang disumbang paket ini + tipe (READ/AKSI/DESTRUKTIF) + guardrail. Hapus kalau
tak menyumbang tool. Kontrak umum: `docs/00-reference/50-workspace/50-mcp-tools.md`.}

## Batas dependency

{Dependency ke inti (harus wajar & satu-arah). Inti 0-dependency balik ke paket — sebut acid
test: hapus folder paket → core tetap boot.}

## Lihat juga

- Kontrak platform: [`docs/00-reference/50-workspace/10-plugins.md`](../../docs/00-reference/50-workspace/10-plugins.md) / [`20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md)
