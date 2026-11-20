<?php

namespace App\Widgets\AiChat\Support;

use App\Services\P2pService;
use Illuminate\Support\Facades\Log;
use Throwable;

/** Contact-path gate: only endpoints in the P2P daemon's contact directory get answered. */
final class KnownContacts
{
    public static function has(P2pService $p2p, string $endpointId): bool
    {
        if ($endpointId === '') {
            return false;
        }

        try {
            $contacts = $p2p->listContacts();
        } catch (Throwable $e) {
            Log::warning('ai-chat: contact directory unreadable, contact question dropped: '.$e->getMessage());

            return false;
        }

        return in_array($endpointId, array_column($contacts, 'endpoint_id'), true);
    }
}
