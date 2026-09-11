<?php

return [
    // Aturan anti-abuse MigrationGuard (Fase 3, Langkah 2 poin 7).
    'migration' => [
        'cooldown_hours' => 24,
        'max_per_period' => 3,
        'period_days' => 90,
    ],

    // Penyimpanan artifact release content-addressed (ArtifactStore).
    // Gitignored & di luar public/ — akses byte selalu lewat controller,
    // tidak pernah URL statis.
    'artifacts' => [
        'path' => storage_path('app/dmarket/artifacts'),
    ],
];
