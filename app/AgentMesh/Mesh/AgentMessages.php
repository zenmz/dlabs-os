<?php

namespace App\AgentMesh\Mesh;

use App\AgentMesh\Inbound\ApprovalQueue;
use App\AgentMesh\Inbound\InboundRequests;
use Illuminate\Support\Carbon;

/** Mailbox wire names for agent traffic; the kernel treats them as opaque labels. */
final class AgentMessages
{
    public const APP = 'dagent';

    public const CARD = 'agent.card';

    public const ASK = 'agent.ask';

    public const ANSWER = 'agent.answer';

    public const ACTION_REQUEST = 'agent.action_request';

    public const ACTION_RESULT = 'agent.action_result';

    public const THREAD_OPEN = 'agent.thread_open';

    public const THREAD_CLOSE = 'agent.thread_close';

    public const ANSWER_STATUSES = ['answered', 'denied', 'unavailable', 'pending_approval', 'closed'];

    public const ACTION_STATUSES = ['done', 'rejected', 'failed', 'unavailable'];

    public const TEXT_MAX = 20000;

    public const CORR_ID_PATTERN = '/^[A-Za-z0-9-]{8,64}$/';

    /** Slack for a request that waits in the asker's outbox or a relay before the responder sees it. */
    public const DELIVERY_GRACE_HOURS = 24;

    /**
     * Absolute end of an action request, sent as `deadline` (unix seconds): the responder's approval window, the
     * capability's async limit, the wait for a model daemon, and delivery slack. Both sides stop at it.
     */
    public static function actionDeadline(int $asyncMinutes, ?\DateTimeInterface $from = null): Carbon
    {
        return Carbon::instance($from ?? now())->addDays(ApprovalQueue::EXPIRY_DAYS)
            ->addMinutes($asyncMinutes)->addHours(InboundRequests::WAIT_HOURS + self::DELIVERY_GRACE_HOURS);
    }
}
