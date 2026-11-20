<?php

return [

    // The workspace is always same-origin; an empty list fails cross-site preflight, a second net if a route group omits `browser.origin`.
    'paths' => ['api/*'],

    'allowed_methods' => ['*'],

    'allowed_origins' => [],

    'allowed_origins_patterns' => [],

    'allowed_headers' => ['*'],

    'exposed_headers' => [],

    'max_age' => 0,

    'supports_credentials' => false,

];
