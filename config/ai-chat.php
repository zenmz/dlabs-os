<?php

return [
    /*
    |--------------------------------------------------------------------------
    | Guard widget AI Chat
    |--------------------------------------------------------------------------
    |
    | Single-user localhost — guard ini semata cegah flooding tak sengaja &
    | biaya kabur, bukan kontrol multi-tenant. Angka bisa diubah lewat .env.
    |
    | rate_per_minute  : maksimum pesan per menit per sesi (anti-spam).
    | daily_cost_cap   : batas total biaya CLI (USD) per hari. Sekali akumulasi
    |                    hari ini mencapai cap, pesan baru ditolak 429 sampai
    |                    ganti hari. 0 = nonaktifkan cost cap.
    | currency         : mata uang TAMPILAN biaya di UI ('usd'|'idr') — biaya
    |                    asli selalu USD (satuan asli Claude Code CLI), ini
    |                    cuma konversi tampilan.
    | usd_to_idr_rate  : kurs dipakai kalau currency='idr'.
    */
    'rate_per_minute' => (int) env('AI_CHAT_RATE_PER_MINUTE', 12),

    'daily_cost_cap' => (float) env('AI_CHAT_DAILY_COST_CAP', 5.0),

    'currency' => env('AI_CHAT_CURRENCY', 'usd'),

    'usd_to_idr_rate' => (float) env('AI_CHAT_USD_TO_IDR_RATE', 16300),
];
