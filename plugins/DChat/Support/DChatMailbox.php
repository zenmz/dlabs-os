<?php

namespace App\Plugins\DChat\Support;

/**
 * Kosakata mailbox app `dchat`. Kernel memperlakukan `app` dan `type` sebagai label opaque
 * (ADR-201), jadi definisi protokolnya hanya di sini.
 *
 * Percakapan dan kiriman paket berbagi app `dchat`. Yang memisahkan keduanya `msg_type`, dan
 * tiap listener menyaring miliknya sendiri.
 *
 * `id` mesti unik per peristiwa, bukan per entitas: kernel membuang duplikat `(app,id)` tanpa
 * error. Id kiriman paket diturunkan dari `job_id` yang baru di tiap tawaran.
 *
 * Kiriman paket terdiri dari empat langkah, dan byte berpindah di langkah ketiga:
 * `install-request` (metadata) → `install-accept`/`install-decline` → `install-ready`
 * (byte sudah didorong) → `install-result`.
 */
final class DChatMailbox
{
    public const APP = 'dchat';

    /** App kiriman paket versi lama; frame-nya dibalas penolakan, tidak diproses. */
    public const LEGACY_APP = 'dnode';

    /** Salinan pesan grup untuk anggota yang offline; sengaja bukan `msg`, karena listener inti melipat `msg` sebagai 1:1. */
    public const TYPE_GROUP_MSG = 'gmsg';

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
