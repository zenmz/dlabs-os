<?php

namespace App\Plugins\DChat\Support;

/**
 * Mailbox vocabulary of the `dchat` app. The kernel treats `app` and `type` as opaque labels,
 * so the protocol is defined only here.
 *
 * Conversations and package transfers share the `dchat` app, split by `msg_type`; each listener
 * filters its own.
 *
 * `id` must be unique per event, not per entity: the kernel drops `(app,id)` duplicates silently.
 * Package transfer ids derive from the `job_id`, which is fresh on every offer.
 *
 * A package transfer has four steps, and bytes move in the third:
 * `install-request` (metadata) → `install-accept`/`install-decline` → `install-ready`
 * (bytes pushed) → `install-result`.
 */
final class DChatMailbox
{
    public const APP = 'dchat';

    /** Legacy package transfer app; its frames are declined, not processed. */
    public const LEGACY_APP = 'dnode';

    /** Group message copy for offline members; deliberately not `msg` because the core listener folds `msg` as 1:1. */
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
