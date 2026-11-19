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

    // Kernel di bawah 1.3.0 tak mengenal alias `browser.origin` (ADR-125), jadi paket yang memakainya gagal dimuat di sana.
    // Kernel di bawah 1.4.0 tak punya `ctx.window.onArgs` (ADR-126); paket yang tak mendeteksinya gagal di sana.
    // Kernel di bawah 1.5.0 tak punya registry kartu (ADR-123), `ctx.window.close` dan `unmount(container)` (ADR-124).
    // Kernel di bawah 1.6.0 tak punya `ctx.window.setTitle`.
    'kernel_version' => env('KERNEL_VERSION', '1.6.0'),

];
