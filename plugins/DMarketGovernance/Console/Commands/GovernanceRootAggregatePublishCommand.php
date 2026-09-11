<?php

namespace App\Plugins\DMarketGovernance\Console\Commands;

use App\Licensing\Store\RootPolicyStore;
use DLabs\DMarketLicensingKit\Issuance\AuthorityEventBuilder;
use DLabs\DMarketLicensingKit\Issuance\IssuanceJournal;
use DLabs\DMarketLicensingKit\Issuance\RootCeremonyPublisher;
use DLabs\DMarketLicensingKit\KeyVault\RootCeremonyAggregator;
use Illuminate\Console\Command;

/**
 * Langkah 3 root ceremony — gabungkan {key_id,signature} yang dikumpulkan
 * dari tiap root holder (`governance:root:sign-share`) via
 * `RootCeremonyAggregator::aggregate()`, lalu `RootCeremonyPublisher::publish()`
 * (verifikasi threshold + ingest lokal + broadcast p2p).
 */
class GovernanceRootAggregatePublishCommand extends Command
{
    protected $signature = 'governance:root:aggregate-publish {request-id} {signatures-file : path JSON array [{key_id,signature}, ...] hasil kumpulan tiap holder}';

    protected $description = 'Aggregate signature root + publish AuthorityEvent root-authored (langkah 3 root ceremony)';

    public function handle(IssuanceJournal $journal, RootCeremonyPublisher $publisher, RootPolicyStore $rootPolicyStore): int
    {
        $requestId = $this->argument('request-id');
        $signaturesFile = $this->argument('signatures-file');

        if (! is_file($signaturesFile)) {
            $this->error("File tidak ditemukan: {$signaturesFile}");

            return self::FAILURE;
        }

        $signatureEntries = json_decode(file_get_contents($signaturesFile), true);
        if (! is_array($signatureEntries)) {
            $this->error("Isi {$signaturesFile} bukan JSON array valid.");

            return self::FAILURE;
        }

        $entry = $journal->find($requestId);
        if ($entry === null) {
            $this->error("Journal request {$requestId} tidak ditemukan — jalankan governance:root:draft dulu.");

            return self::FAILURE;
        }

        $unsigned = AuthorityEventBuilder::fromUnsignedPayload($entry->unsigned_payload['event']);

        $policy = $rootPolicyStore->current();

        $aggregated = RootCeremonyAggregator::aggregate($signatureEntries, $policy->rootKeys, $unsigned->signingBytes());

        $this->info(sprintf('Signature valid & unik: %d dari %d root key terdaftar (threshold %d).', count($aggregated), count($policy->rootKeys), $policy->threshold));

        try {
            $event = $publisher->publish($requestId, $aggregated, $policy);
        } catch (\Throwable $e) {
            $this->error("Gagal publish: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info('AuthorityEvent root-authored berhasil dipublish.');
        $this->line('event_id: '.$event->eventId);
        $this->line('event_hash: '.$event->eventHash());

        return self::SUCCESS;
    }
}
