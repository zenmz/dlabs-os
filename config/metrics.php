<?php

return [
    // Base HTTP daemon metricsd (lokal, DIPANGGIL LARAVEL sendiri via Http:: — mis.
    // MCP tool snapshot/history). Port default sejajar dgn manifest widget metrics
    // (daemons/metrics + resources/js/widgets/metrics/manifest.json → 3030).
    'daemon_base' => env('METRICS_DAEMON_BASE', 'http://127.0.0.1:3030'),

    // Base daemon yang DIKIRIM KE BROWSER (widget metrics fetch/SSE LANGSUNG ke sini,
    // bukan lewat Laravel — lihat resources/js/widgets/metrics/metricsStore.js).
    // Default = sama dgn daemon_base (satu mesin/localhost). Beda cuma kalau Laravel &
    // browser melihat daemon lewat alamat berbeda — mis. Docker multi-peer dgn
    // port-mapping host≠container (docker-compose.yml, METRICS_DAEMON_BASE_PUBLIC diisi
    // port host per-peer). Pola sama persis dgn config/p2p.php:daemon_base_public.
    'daemon_base_public' => env('METRICS_DAEMON_BASE_PUBLIC', env('METRICS_DAEMON_BASE', 'http://127.0.0.1:3030')),
];
