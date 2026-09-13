<?php

return [

    /*
    |--------------------------------------------------------------------------
    | Third Party Services
    |--------------------------------------------------------------------------
    |
    | This file is for storing the credentials for third party services such
    | as Mailgun, Postmark, AWS and more. This file provides the de facto
    | location for this type of information, allowing packages to have
    | a conventional file to locate the various service credentials.
    |
    */

    'postmark' => [
        'key' => env('POSTMARK_API_KEY'),
    ],

    'resend' => [
        'key' => env('RESEND_API_KEY'),
    ],

    'ses' => [
        'key' => env('AWS_ACCESS_KEY_ID'),
        'secret' => env('AWS_SECRET_ACCESS_KEY'),
        'region' => env('AWS_DEFAULT_REGION', 'us-east-1'),
    ],

    'slack' => [
        'notifications' => [
            'bot_user_oauth_token' => env('SLACK_BOT_USER_OAUTH_TOKEN'),
            'channel' => env('SLACK_BOT_USER_DEFAULT_CHANNEL'),
        ],
    ],

    'unsplash' => [
        'key' => env('UNSPLASH_ACCESS_KEY'),
    ],

    // Runner proses DLabsOS (daemons/drunner/). Laravel cuma BERTANYA ke sini —
    // untuk tahu daemon mana yang sudah pindah tuan dari launchd ke runner, supaya
    // daemon:sync tidak menulis plist yang menyalakan salinan kedua. Token dibaca
    // dari storage/daemons/drunner/token, bukan dari .env (runner yang menulisnya).
    'drunner' => [
        'url' => env('DRUNNER_URL', 'http://127.0.0.1:3034'),
        'timeout' => (int) env('DRUNNER_TIMEOUT', 5),
        // Keberadaan berkas ini = "runner pernah terpasang di mesin ini", dan itu
        // yang membedakan mesin tanpa runner (dilayani launchd seperti dulu) dari
        // runner yang terpasang tapi sedang diam (sync berhenti, tidak menebak).
        'token_path' => env('DRUNNER_TOKEN_PATH', storage_path('daemons/drunner/token')),
    ],

    // Daemon Python persisten untuk AI Chat desktop widget (lihat widgets/AiChat/daemon/ai-chat/
    // + AiChatService). Cuma dihubungi Laravel, tidak pernah dari browser — transportnya Unix
    // socket di POSIX dan loopback TCP di Windows (lihat App\Support\AichatdTransport). Keduanya
    // bukan secret, aman di-commit sebagai default; artefaknya hidup di storage/daemons/ai-chat/.
    'aichatd' => [
        'socket' => env('AICHATD_SOCKET', storage_path('daemons/ai-chat/aichatd.sock')),
        // Kosong = pakai Unix socket di atas. Diisi = pakai loopback TCP, dan itu satu-satunya
        // jalur di Windows: CPython di sana tak punya AF_UNIX, jadi `uvicorn --uds` tak bisa bind.
        'base' => env('AICHATD_BASE', PHP_OS_FAMILY === 'Windows' ? 'http://127.0.0.1:3036' : ''),
        // Folder "rumah" asisten (cwd daemon). Harus sama dengan WORKSPACE_DIR di
        // daemons/ai-chat/config.py. HARUS di luar repo server.test (bukan storage/app/...)
        // — Claude Code CLI meresolve "project" utk AutoMem/CLAUDE.md dgn jalan ke atas dari
        // cwd sampai ketemu root git terdekat, bukan dari cwd literal. Nested di repo ini
        // bikin CLAUDE.md + AutoMem repo (punya sesi coding lain) ikut ke tiap giliran chat
        // asisten.
        // Windows has no HOME; USERPROFILE is the only home variable there.
        'workspace' => env('AICHAT_WORKSPACE', rtrim((string) (getenv('HOME') ?: getenv('USERPROFILE')), '/\\').'/.dlabsos/ai-chat/workspace'),
        // MCP server Laravel (routes/ai.php) yang di-connect aichatd. Laravel menyuntik
        // URL+token ini ke mcp_servers yang dikirim ke daemon tiap turn. URL loopback ke
        // port Octane FrankenPHP. Token bersama diverifikasi VerifyMcpToken.
        'mcp_url' => env('AICHAT_MCP_URL', 'http://127.0.0.1:5758/mcp/dlabs'),
        'mcp_token' => env('AICHAT_MCP_TOKEN', ''),
    ],

];
