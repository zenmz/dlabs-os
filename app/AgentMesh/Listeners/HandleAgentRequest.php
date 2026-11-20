<?php

namespace App\AgentMesh\Listeners;

use App\AgentMesh\Inbound\InboundRequests;
use App\AgentMesh\Mesh\AgentMessages;
use App\Events\P2pInboundEvent;
use Illuminate\Database\QueryException;
use Illuminate\Http\Client\ConnectionException;
use Illuminate\Http\Client\RequestException;
use PDOException;
use Throwable;

/** A peer-crafted request never throws; database and local daemon errors do, so the frame stays un-acked and is replayed. */
class HandleAgentRequest
{
    public function __construct(private InboundRequests $requests) {}

    public function handle(P2pInboundEvent $event): void
    {
        $frame = $event->payload;
        if (($frame['type'] ?? null) !== 'mailbox' || ($frame['app'] ?? null) !== AgentMessages::APP
            || ! in_array($frame['msg_type'] ?? null, [AgentMessages::ASK, AgentMessages::ACTION_REQUEST], true)) {
            return;
        }

        try {
            $this->requests->handle($frame);
        } catch (QueryException|PDOException|ConnectionException|RequestException $e) {
            throw $e;
        } catch (Throwable $e) {
            report($e);
        }
    }
}
