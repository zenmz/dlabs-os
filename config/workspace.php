<?php

return [

    /*
    |--------------------------------------------------------------------------
    | Versi Kernel Workspace
    |--------------------------------------------------------------------------
    |
    | Versi kontrak kernel (core Laravel + shell Svelte + kontrak plugin/widget/
    | daemon/provision). Dipakai untuk validasi kompatibilitas saat memasang
    | paket plugin/widget dari instalasi lain: manifest boleh menyatakan
    | "compat": { "min_kernel": "x.y.z" }, dan PluginPackager::import menolak
    | paket yang butuh kernel lebih baru dari yang terpasang.
    |
    | Naikkan saat mengubah kontrak yang breaking (mis. skema manifest, kontrak
    | mount/mountSurface, blok daemon/provision).
    |
    */

    // Kernel versions: 1.3.0 added the `browser.origin` alias, 1.4.0 `ctx.window.onArgs`, 1.5.0 the card registry/`ctx.window.close`/`unmount(container)`, 1.6.0 `ctx.window.setTitle`, 1.7.0 `ctx.assistant`.
    'kernel_version' => env('KERNEL_VERSION', '1.7.0'),

];
