<?php

return [
    'package_not_installed' => 'Paket :type ":slug" tidak terpasang di mesin ini.',
    'artifact_too_large' => 'Paket :size MB melewati plafon blob kernel 64 MB dan transfer blob tak punya resume.',
    'artifact_gone' => 'Artefak tawaran ini sudah tak ada di disk pengirim.',
    'blob_id_mismatch' => 'Kernel menyimpan blob sebagai :actual, bukan :expected.',
    'blob_id_mismatch_short' => 'id blob kernel tak cocok sha256 artefak',
    'export_dir_failed' => 'Gagal menyiapkan :dir.',
    'push_failed' => 'Gagal menawarkan paket: :error',

    'job_not_found' => 'Kiriman itu tidak ada di mesin ini.',
    'decide_failed' => 'Gagal mengirim keputusan: :error',
    'offer_not_pending' => 'Tawaran itu sudah diputuskan.',
    'offer_expired' => 'Tawaran ini kedaluwarsa sebelum diputuskan.',
    'declined_by_user' => 'Ditolak di node tujuan.',
    'too_many_offers_from_sender' => 'Node ini sudah menahan :max tawaran dari kamu yang belum diputuskan.',
    'too_many_offers_total' => 'Node ini sudah menahan :max tawaran yang belum diputuskan.',
    'adoption_removed' => 'Node ini tak lagi mengenal konsep pengelola — tawarkan paketnya, tiap kiriman diputuskan sendiri.',
    'legacy_app' => 'Kiriman paket sudah pindah ke DChat di node ini — perbarui node pengirim, versinya bicara protokol yang tak ada lagi pendengarnya di sini.',

    'sender_lacks_bytes' => 'Pengirim terjangkau tapi tak punya byte artefaknya.',
    'sha256_mismatch' => 'sha256 artefak tak cocok dengan yang dikabarkan pengirim.',
    'slug_mismatch' => 'Slug di manifest artefak tak cocok dengan yang dikabarkan pengirim.',
    'protected_package' => 'Paket bawaan OS tak boleh ditimpa lewat kiriman antar-node.',
    'daemon_no_runner_here' => 'Paket ini membawa daemon, tapi mesin ini tak punya runner daemon (drunnerd/launchd) sehingga daemonnya tak akan pernah menyala.',
    'frontend_no_npm_here' => 'Paket ini punya frontend, tapi mesin ini tak punya npm — bundle-nya tak akan pernah terbentuk dan window-nya terbuka kosong.',
    'zip_unreadable' => 'Artefak bukan zip yang bisa dibuka.',
    'manifest_missing' => 'Artefak tak punya manifest.json yang terbaca.',
    'daemon_unreachable' => 'Daemon P2P belum terjangkau, jadi grup belum bisa disimpan di node ini.',
];
