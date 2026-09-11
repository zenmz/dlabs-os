<?php

return [
    /*
    | Direktori yang berisi biner `npm`/`node`. Queue worker (launchd) mewarisi PATH
    | homebrew saja, TIDAK termasuk nvm — jadi RebuildAssetsJob perlu tahu di mana npm.
    | Kosongkan (null) untuk auto-deteksi dari ~/.nvm/versions/node/<versi terbaru>/bin.
    */
    'node_bin' => env('DSYSTEM_NODE_BIN'),

    // Timeout tiap langkah rebuild (detik). npm run build bisa lama.
    'rebuild_timeout' => (int) env('DSYSTEM_REBUILD_TIMEOUT', 600),
];
