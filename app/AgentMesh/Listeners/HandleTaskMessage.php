<?php

namespace App\AgentMesh\Listeners;

use App\AgentMesh\Tasks\TaskHandlerFailed;
use App\AgentMesh\Tasks\TaskInbox;
use App\Events\P2pInboundEvent;
use Illuminate\Database\QueryException;
use Illuminate\Http\Client\ConnectionException;
use Illuminate\Http\Client\RequestException;
use PDOException;
use Throwable;

/** `dtask/*`; a crafted payload never throws, database, local daemon, and handler failures do so the frame is replayed. */
class HandleTaskMessage
{
    public function __construct(private TaskInbox $inbox) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;
        if (($frame['type'] ?? null) !== 'mailbox' || ($frame['app'] ?? null) !== TaskInbox::APP) {
            return;
        }

        try {
            $this->inbox->handleFrame($frame);
        } catch (QueryException|PDOException|ConnectionException|RequestException|TaskHandlerFailed $e) {
            throw $e;
        } catch (Throwable $e) {
            report($e);
        }
    }
}
