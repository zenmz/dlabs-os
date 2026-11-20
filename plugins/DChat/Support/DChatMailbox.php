<?php

namespace App\Plugins\DChat\Support;

/**
 * Mailbox vocabulary for package transfers; Rust treats `app`/`type` as opaque labels.
 * Mailbox `id` must be unique per EVENT, not per entity: kernel dedupe on `(app,id)` drops duplicates silently.
 * Steps: `install-request` → `install-accept`/`install-decline` → `install-ready` (bytes pushed) → `install-result`.
 */
final class DChatMailbox
{
    public const APP = 'dchat';

    /** Old-version peers still use a separate app for package transfers; they get a decline and are not processed. */
    public const LEGACY_APP = 'dnode';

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
