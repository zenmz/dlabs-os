# Widget: Greeting (`greeting`)

Sapaan personal + jam + pantun harian di pojok kiri-atas desktop. Widget **paling ringan** —
frontend-only, tanpa backend, tanpa daemon. README ini = dokumen paket (ikut `widget:pack`).
Kontrak sistem widget umum: [`docs/00-reference/50-workspace/20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md).

## Peta paket (satu folder)

`widgets/Greeting/`: `manifest.json` + `GreetingServiceProvider.php` + `routes.php`
(route API pantun harian) di akar, frontend di `frontend/` (`main.js`,
`Greeting.svelte`). Tak ada daemon, tak ada migration.

## Surface

Satu surface `greeting` ber-`kind: overlay` di pojok kiri-atas, `pointer-events: none`
(click-through — tidak menghalangi interaksi desktop di belakangnya).

## Lihat juga

- Kontrak sistem widget (platform): [`docs/00-reference/50-workspace/20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md)
