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

    // 1.2.0: satu folder per paket — isi .zip kini datar di akar (bukan
    // backend/{Nama} + frontend/), dan source daemon bersarang di daemon/{slug}.
    // Kernel 1.2.0 masih membaca bentuk lama, tapi kernel LAMA tak bisa membaca
    // bentuk baru — karena itu tiap paket di repo ini berkompat.min_kernel 1.2.0.
    'kernel_version' => env('KERNEL_VERSION', '1.2.0'),

];
