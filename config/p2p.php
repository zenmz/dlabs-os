<?php

return [
    // Base HTTP daemon p2pd (lokal, DIPANGGIL LARAVEL sendiri via Http:: — proxy
    // kontak dkk). Satu sumber kebenaran port — sejajar dgn metrics yang baca port
    // dari manifest daemon.
    'daemon_base' => env('P2P_DAEMON_BASE', 'http://127.0.0.1:3040'),

    // Base daemon yang DIKIRIM KE BROWSER (SDK kernel ctx.p2p fetch LANGSUNG ke
    // sini, bukan lewat Laravel — lihat resources/js/kernel/p2p/client.js). Default
    // = sama dgn daemon_base (kasus normal: satu mesin, satu port). Beda cuma kalau
    // Laravel & browser melihat daemon lewat alamat berbeda — mis. container Docker
    // dgn port-mapping host≠container (lihat docker-compose.multi-peer.yml,
    // P2P_DAEMON_BASE_PUBLIC di sana diisi port host, P2P_DAEMON_BASE dibiarkan
    // default container-internal).
    'daemon_base_public' => env('P2P_DAEMON_BASE_PUBLIC', env('P2P_DAEMON_BASE', 'http://127.0.0.1:3040')),

    // Path config.json daemon yang ditulis Laravel (P2pService) saat relay diganti.
    // Daemon membacanya saat start; ganti relay = tulis file + restart daemon.
    'config_path' => env('P2P_CONFIG_PATH', storage_path('daemons/p2p/config.json')),

    // Blob store daemon (content-addressed, nama file = sha256 hex konten) — dipakai
    // `P2pService::blobPath()` untuk membaca byte yang sudah ditarik/dikirim daemon,
    // dan oleh jalur publikasi release untuk MENARUH byte artifact di sini supaya
    // peer lain bisa menariknya (`POST /blobs/pull`). Layout dimiliki kernel
    // (`incoming_dir` di daemons/p2p/src/boot.rs = {runtime_dir}/incoming); diletakkan
    // di config supaya kasus daemon-beda-path (container) tetap bisa dilayani.
    'blob_dir' => env('P2P_BLOB_DIR', storage_path('daemons/p2p/incoming')),

    // Relay iroh. Kosong = pakai relay default n0 (mode-1, untuk test). Isi URL relay
    // self-host (mode-2) begitu siap — discovery tetap jalan, hanya relay yang diganti.
    'relay_url' => env('P2P_RELAY_URL', ''),

    // ICE server untuk media WebRTC (call/screen-share/voice) di browser. STUN publik cukup
    // untuk NAT cone; TURN (coturn di box relay user) wajib untuk symmetric NAT/CGNAT.
    'ice' => [
        ['urls' => 'stun:stun.l.google.com:19302'],
    ],

    // TURN (coturn) opsional — kredensial time-limited digenerate P2pService::iceServers()
    // pakai skema REST coturn (`use-auth-secret`), jadi shared-secret TAK pernah bocor ke
    // browser. Kosongkan (default) = TURN mati, call tetap jalan via STUN di cone-NAT/LAN.
    // Set di coturn: `use-auth-secret` + `static-auth-secret=<P2P_TURN_SECRET>`.
    'turn' => [
        // Daftar URL TURN dipisah koma, mis. "turn:relay.example:3478,turns:relay.example:5349".
        'urls' => env('P2P_TURN_URLS', ''),
        // Shared secret coturn (static-auth-secret). Kosong = TURN dinonaktifkan.
        'secret' => env('P2P_TURN_SECRET', ''),
        // Masa berlaku kredensial (detik) sejak digenerate. 1 jam cukup untuk satu sesi call.
        'ttl' => (int) env('P2P_TURN_TTL', 3600),
        // Label diselipkan ke username (informational, muncul di log coturn).
        'label' => env('P2P_TURN_LABEL', 'dlabs'),
    ],

    // Presence cache publik — Cloudflare Worker cache-rotate (lihat
    // daemons/p2p/presence-worker/) utk fitur "cari handle online" di add-contact.
    // Aktif otomatis (tak ada toggle enabled terpisah): heartbeat jalan selama nilai
    // ini tidak kosong. Kosongkan (mis. override Setting via UI) utk mematikan fitur.
    'presence_url' => env('P2P_PRESENCE_URL', 'https://presence.dlabs.id'),
];
