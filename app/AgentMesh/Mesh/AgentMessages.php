<?php

namespace App\AgentMesh\Mesh;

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
}
