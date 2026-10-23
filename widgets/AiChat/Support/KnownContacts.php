<?php

namespace App\Widgets\AiChat\Support;

use App\Services\P2pService;
use Illuminate\Support\Facades\Log;
use Throwable;

/** Gerbang jalur kontak: hanya endpoint yang ada di direktori kontak daemon P2P yang dijawab. */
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
            Log::warning('ai-chat: direktori kontak tak terbaca, pertanyaan kontak dibuang: '.$e->getMessage());

            return false;
        }

        return in_array($endpointId, array_column($contacts, 'endpoint_id'), true);
    }
}
