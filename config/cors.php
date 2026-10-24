<?php

return [

    // Workspace selalu same-origin; daftar kosong membuat preflight lintas situs gagal, jaring kedua bila grup rute lupa memasang `browser.origin` (ADR-125).
    'paths' => ['api/*'],

    'allowed_methods' => ['*'],

    'allowed_origins' => [],

    'allowed_origins_patterns' => [],

    'allowed_headers' => ['*'],

    'exposed_headers' => [],

    'max_age' => 0,

    'supports_credentials' => false,

];
