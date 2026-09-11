<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use App\Licensing\DomainSeparation;
use App\Licensing\Governance\AuthorityEvent;
use DLabs\DMarketLicensingKit\Issuance\Models\JournalEntry;
use Illuminate\Support\Str;

/**
 * Langkah 1 ceremony root (dipanggil `DMarketAdmin`, mis. `governance:root:draft`):
 * bangun AuthorityEvent root-authored UNSIGNED (authority_pubkey=null,
 * root_signatures=null) + journal `remember()` status pending. Tiap root
 * holder generate share (menandatangani `signingBytes()` event ini) secara
 * terpisah — lihat `RootCeremonyPublisher` utk langkah aggregate+publish.
 */
final class RootCeremonyDraft
{
    public function __construct(private readonly IssuanceJournal $journal) {}

    public function draft(string $action, array $unsignedAuthorityEventPayloadArray, string $requestId, ?int $rootEpoch = null): JournalEntry
    {
        $rootEpoch ??= (int) config('licensing.root_policy.epoch', 1);
        $authorityId = 'root:epoch'.$rootEpoch;

        $tip = AuthorityEventBuilder::tipFor($authorityId);

        $event = new AuthorityEvent(
            networkId: DomainSeparation::NETWORK_ID,
            eventId: (string) Str::uuid(),
            action: $action,
            authorityId: $authorityId,
            authorityPubkey: null,
            authoritySequence: ($tip?->authority_sequence ?? 0) + 1,
            prevAuthorityHash: $tip?->event_hash,
            payload: $unsignedAuthorityEventPayloadArray,
            rootEpoch: $rootEpoch,
            signature: null,
            rootSignatures: null,
        );

        return $this->journal->remember($requestId, 'authority-event', $action, ['event' => $event->payload()], $event->eventHash());
    }
}
