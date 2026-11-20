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

    // drunner process runner (daemons/drunner/): Laravel only queries it to learn which daemons moved from launchd to the runner; token read from storage/daemons/drunner/token.
    'drunner' => [
        'url' => env('DRUNNER_URL', 'http://127.0.0.1:3034'),
        'timeout' => (int) env('DRUNNER_TIMEOUT', 5),
        // Presence of this file = "the runner was installed here", which distinguishes launchd-served machines from an installed-but-idle runner.
        'token_path' => env('DRUNNER_TOKEN_PATH', storage_path('daemons/drunner/token')),
    ],

    // Persistent AI Chat daemon (widgets/AiChat/daemon/ai-chat/), reached only from Laravel: Unix socket on POSIX, loopback TCP on Windows (App\Support\AichatdTransport).
    'aichatd' => [
        'socket' => env('AICHATD_SOCKET', storage_path('daemons/ai-chat/aichatd.sock')),
        // Empty = Unix socket; set = loopback TCP, the only option on Windows (no AF_UNIX for `uvicorn --uds`).
        'base' => env('AICHATD_BASE', PHP_OS_FAMILY === 'Windows' ? 'http://127.0.0.1:3036' : ''),
        // Assistant home (daemon cwd); must match WORKSPACE_DIR in daemons/ai-chat/config.py and sit OUTSIDE this repo, or Claude Code resolves the repo's CLAUDE.md/AutoMem into every chat turn.
        // Windows has no HOME; USERPROFILE is the only home variable there.
        'workspace' => env('AICHAT_WORKSPACE', rtrim((string) (getenv('HOME') ?: getenv('USERPROFILE')), '/\\').'/.dlabsos/ai-chat/workspace'),
        // Laravel MCP server (routes/ai.php) injected into the daemon's mcp_servers each turn; loopback to the Octane port, guarded by VerifyMcpToken.
        'mcp_url' => env('AICHAT_MCP_URL', 'http://127.0.0.1:5758/mcp/dlabs'),
        'mcp_token' => env('AICHAT_MCP_TOKEN', ''),
        // Same variable aichatd reads as the per-turn cap of isolated sessions; reserved against the contact cap before each agent answer.
        'isolated_max_budget_usd' => (float) env('AICHATD_ISOLATED_MAX_BUDGET_USD', 0.05),
    ],

];
