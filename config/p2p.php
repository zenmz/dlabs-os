<?php

return [
    // Local p2pd HTTP base, called by Laravel itself.
    'daemon_base' => env('P2P_DAEMON_BASE', 'http://127.0.0.1:3040'),

    // Daemon base sent to the browser (ctx.p2p fetches it directly); differs from daemon_base only when Laravel and the browser see the daemon at different addresses (e.g. Docker port mapping).
    'daemon_base_public' => env('P2P_DAEMON_BASE_PUBLIC', env('P2P_DAEMON_BASE', 'http://127.0.0.1:3040')),

    // Daemon config.json written by P2pService on relay change; the daemon reads it at start.
    'config_path' => env('P2P_CONFIG_PATH', storage_path('daemons/p2p/config.json')),

    // Daemon blob store (content-addressed, file name = sha256 hex); layout owned by the kernel (`incoming_dir` in daemons/p2p/src/boot.rs), configurable for container paths.
    'blob_dir' => env('P2P_BLOB_DIR', storage_path('daemons/p2p/incoming')),

    // iroh relay. Empty = default n0 relay; set a self-hosted relay URL to replace it (discovery unaffected).
    'relay_url' => env('P2P_RELAY_URL', ''),

    // ICE servers for browser WebRTC media; public STUN suffices for cone NAT, TURN is needed for symmetric NAT/CGNAT.
    'ice' => [
        ['urls' => 'stun:stun.l.google.com:19302'],
    ],

    // Optional TURN (coturn): time-limited credentials from P2pService::iceServers() (REST `use-auth-secret`), so the shared secret never reaches the browser; empty = TURN off.
    'turn' => [
        // Comma-separated TURN URLs, e.g. "turn:relay.example:3478,turns:relay.example:5349".
        'urls' => env('P2P_TURN_URLS', ''),
        // coturn static-auth-secret; empty disables TURN.
        'secret' => env('P2P_TURN_SECRET', ''),
        // Credential lifetime in seconds.
        'ttl' => (int) env('P2P_TURN_TTL', 3600),
        // Label embedded in the username (shows in coturn logs).
        'label' => env('P2P_TURN_LABEL', 'dlabs'),
    ],

    // Public presence cache (self-hosted Redis/Valkey KV) for online-handle lookup and community directory bootstrap; defaults to dietnyaman.co.id:8084.
    'presence_url' => env('P2P_PRESENCE_URL', 'http://dietnyaman.co.id:8084'),
];
