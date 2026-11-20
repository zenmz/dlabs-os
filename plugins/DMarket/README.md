# DMarket — DLabsOS App Store

Buyer-side storefront: licenses are bought, activated, and their packages installed here.
Architecture and market docs: [`docs/`](docs/README.md).

## Layout

```
plugins/DMarket/
├── manifest.json
├── routes.php                       # api/plugins/dmarket/*
├── Http/Controllers/
│   ├── DMarketBuyerController.php   # catalog, orders, entitlements
│   └── DMarketPackageController.php # pull & install release bytes
├── Listeners/
│   └── LicenseOrderMailboxListener.php
└── frontend/
    ├── main.js · App.svelte · context.js
    ├── store/market.svelte.js
    └── components/storefront/ · components/packages/
```

Controllers are HTTP glue only. Domain logic lives in core (`App\Licensing\*`, `App\Commerce\*`)
so that activating DLabsOS never depends on a storefront plugin.

## Rules

| Rule | Why |
|---|---|
| A license grants usage rights; a package delivers the bytes. They have separate routes and screens. | "License active, bytes not yet arrived" is a normal state; merging them makes it look like a fault. |
| Physical goods live in the separate `DMarketGoods` package/window. | Guarantees differ sharply (self-signed, no cert chain, hand-over as the end, disputes recorded not decided). One window would suggest equal guarantees. |
| Operator/publisher functions live in other packages: `DMarketGovernance`, `DMarketCatalog`, `DMarketOrderApproval`, `DMarketResellerAdmin`, `DMarketReleasePublishing`, `DMarketOps`. They are not shipped with core. | This package is for ordinary users. See [`docs/README.md`](docs/README.md#decisions). |
| `manifest.json` has `"protected": true`: DMarket is a built-in package and cannot be uninstalled. | It is where licenses are bought and recovered; if it could vanish, the system could not heal itself. |

`plugin:uninstall` stops before touching migrations or files, and `--force` does not override it.
The rule lives in `App\Support\ProtectedPackage`, shared with `widget:uninstall` and
`DSystemInventory` (which gates the DSystem UI and the MCP `UninstallTool`).
