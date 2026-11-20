# Widget: Greeting (`greeting`)

Personal greeting + clock + daily pantun, top-left of the desktop. Lightest widget: frontend plus one API route, no daemon, no migration. Ships with `widget:pack`. General widget contract: [`docs/00-reference/50-workspace/20-widgets.md`](../../docs/00-reference/50-workspace/20-widgets.md).

## Layout (`widgets/Greeting/`)

`manifest.json` + `GreetingServiceProvider.php` + `routes.php` (daily pantun API route) at the root; frontend in `frontend/` (`main.js`, `Greeting.svelte`).

## Surface

One `greeting` surface, `kind: overlay`, top-left, `pointer-events: none` (click-through; never blocks the desktop behind it).
