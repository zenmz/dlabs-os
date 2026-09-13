<?php

namespace App\Plugins\DNode\Support;

/**
 * Kosakata mailbox paket ini. Rust tak pernah tahu arti apa pun di sini — `app` dan
 * `type` diperlakukan label opaque (ADR-201), jadi satu tempat ini adalah seluruh
 * definisi protokolnya.
 *
 * `id` mailbox wajib unik per PERISTIWA, bukan per entitas: dedupe kernel memakai
 * `(app,id)` dan membuang duplikat TANPA galat di kedua sisi. Seluruh id di sini
 * disandarkan pada `job_id` yang lahir baru tiap tawaran.
 *
 * Empat langkah, dan byte baru berpindah di langkah ketiga:
 * `install-request` (metadata) → `install-accept`/`install-decline` → `install-ready`
 * (byte sudah didorong) → `install-result`.
 */
final class DNodeMailbox
{
    public const APP = 'dnode';

    public const TYPE_INSTALL_REQUEST = 'install-request';

    public const TYPE_INSTALL_ACCEPT = 'install-accept';

    public const TYPE_INSTALL_DECLINE = 'install-decline';

    public const TYPE_INSTALL_READY = 'install-ready';

    public const TYPE_INSTALL_RESULT = 'install-result';

    public static function installRequestId(string $jobId): string
    {
        return 'install:'.$jobId;
    }

    public static function installAcceptId(string $jobId): string
    {
        return 'install-accept:'.$jobId;
    }

    public static function installDeclineId(string $jobId): string
    {
        return 'install-decline:'.$jobId;
    }

    public static function installReadyId(string $jobId): string
    {
        return 'install-ready:'.$jobId;
    }

    public static function installResultId(string $jobId, string $state): string
    {
        return 'install-result:'.$jobId.':'.$state;
    }
}
