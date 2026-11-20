<?php

return [
    // Local metricsd HTTP base, called by Laravel itself; default port matches the metrics widget manifest.
    'daemon_base' => env('METRICS_DAEMON_BASE', 'http://127.0.0.1:3030'),

    // Daemon base sent to the browser (widget fetches it directly); differs from daemon_base only when Laravel and the browser see the daemon at different addresses (same as config/p2p.php daemon_base_public).
    'daemon_base_public' => env('METRICS_DAEMON_BASE_PUBLIC', env('METRICS_DAEMON_BASE', 'http://127.0.0.1:3030')),
];
