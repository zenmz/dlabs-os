<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use App\Licensing\DomainSeparation;
use App\Licensing\License\IssuerEvent;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\IngestOutcome;
use App\Licensing\Store\LicenseIngestPipeline;
use App\Licensing\Store\LicenseStore;
use App\Licensing\Store\LicenseTopic;
use App\Licensing\Store\Models\StoredIssuerEvent;
use App\Licensing\Store\WireCodec;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\Issuance\Models\LicenseBundleVaultRecord;
use DLabs\DMarketLicensingKit\KeyVault\UnlockedKey;
use RuntimeException;

/**
 * Orkestrasi utama sisi penerbit lisensi (Fase 3, Langkah 2 poin 5): journal
 * write-ahead -> build-or-replay unsigned event -> sign -> ingest pipeline
 * lokal (dogfood, cert milik issuer sendiri tunduk validasi identik) ->
 * broadcast via P2pService::feedAppend() -> markPublished. Crash di titik
 * mana pun aman di-retry dgn `request_id` yang sama (idempoten, event_hash
 * identik pada retry).
 *
 * KOREKSI (bug WS4 kelas sama `catalog:catch-up`/`license:catch-up`):
 * `feedAppend()` SENDIRI tak men-subscribe node ke topic gossip feed_id
 * (lihat docblock `CatalogPublishService`/`daemons/p2p/src/feed.rs::feed_append`)
 * — tanpa `feedSubscribe()` node penerbit ini tak pernah jadi peer sync bagi
 * buyer yang catch-up LicenseChain forest. Dipanggil SEBELUM tiap append
 * (idempoten di kernel).
 *
 * CATATAN DESAIN (bukan tertulis literal di plan, keputusan sesi ini):
 * `unsigned_payload` journal menyimpan `{'event': IssuerEvent->payload(),
 * 'payload': LicensePayload->toArray()}` — bukan cuma event publik. Alasan:
 * LicensePayload privat mengandung `commitment_salt` acak; kalau builder
 * dipanggil ulang saat retry, salt baru -> commitment baru -> event_hash
 * BEDA dari yang sudah dijournal, melanggar idempotency. Menyimpan payload
 * privat di journal (DB lokal, tak pernah di-broadcast) memastikan retry
 * merekonstruksi LicensePayload yang PERSIS SAMA.
 */
final class LicenseIssuanceService
{
    public function __construct(
        private readonly P2pService $p2p,
        private readonly LicenseIngestPipeline $issuerPipeline,
        private readonly IssuanceJournal $journal,
        private readonly LicenseStore $store,
        private readonly MigrationGuard $migrationGuard,
    ) {}

    /** @return array{event: IssuerEvent, payload: ?LicensePayload} */
    public function issue(
        string $issuerCertId,
        string $productId,
        string $kind,
        ?string $nodePubkey,
        ?int $effectiveExpiry,
        string $termsHash,
        ?string $orderRefHash,
        array $authorizationRefs,
        UnlockedKey $key,
        int $now,
        ?string $requestId = null,
    ): array {
        $tip = $this->store->tipFor($key->publicKeyHex);

        $requestId ??= hash('sha256', json_encode([
            'action' => 'issue', 'issuer_cert_id' => $issuerCertId, 'product_id' => $productId,
            'kind' => $kind, 'node_pubkey' => $nodePubkey, 'effective_expiry' => $effectiveExpiry,
            'terms_hash' => $termsHash, 'order_ref_hash' => $orderRefHash,
            'authorization_refs' => $authorizationRefs, 'issuer_pubkey' => $key->publicKeyHex,
            'tip_hash' => $tip?->event_hash,
        ]));

        return $this->publishIssuerEvent($requestId, IssuerEvent::ACTION_ISSUE, $key, fn () => IssuerEventBuilder::buildIssue(
            $tip, $key->publicKeyHex, $issuerCertId, $productId, $kind, $nodePubkey,
            $effectiveExpiry, $termsHash, $orderRefHash, $authorizationRefs, $now,
        ));
    }

    /** @return array{event: IssuerEvent, payload: ?LicensePayload} */
    public function renew(LicensePayload $currentPayload, int $additionalTermSeconds, UnlockedKey $key, int $now, ?string $requestId = null): array
    {
        $tip = $this->requireTip($key);

        $requestId ??= hash('sha256', json_encode([
            'action' => 'renew', 'current_commitment' => $currentPayload->commitment(),
            'additional_term_seconds' => $additionalTermSeconds, 'issuer_pubkey' => $key->publicKeyHex,
            'tip_hash' => $tip->event_hash,
        ]));

        return $this->publishIssuerEvent($requestId, IssuerEvent::ACTION_RENEW, $key, fn () => IssuerEventBuilder::buildRenew(
            $tip, $currentPayload, $additionalTermSeconds, $now,
        ));
    }

    /** @return array{event: IssuerEvent, payload: ?LicensePayload} */
    public function revoke(LicensePayload $currentPayload, string $reasonCode, UnlockedKey $key, int $now, ?string $requestId = null): array
    {
        $tip = $this->requireTip($key);

        $requestId ??= hash('sha256', json_encode([
            'action' => 'revoke', 'current_commitment' => $currentPayload->commitment(),
            'reason_code' => $reasonCode, 'issuer_pubkey' => $key->publicKeyHex, 'tip_hash' => $tip->event_hash,
        ]));

        return $this->publishIssuerEvent($requestId, IssuerEvent::ACTION_REVOKE, $key, fn () => IssuerEventBuilder::buildRevoke(
            $tip, $currentPayload, $reasonCode, $now,
        ));
    }

    /** @return array{event: IssuerEvent, payload: ?LicensePayload} */
    public function migrate(
        LicensePayload $currentPayload,
        string $newNodePubkey,
        string $reasonCode,
        string $requesterCertId,
        UnlockedKey $key,
        int $now,
        ?string $requestId = null,
    ): array {
        $tip = $this->requireTip($key);

        [$originalIssuerCertId, $lastMigrateAt, $migrateCountLast90Days] = $this->migrationStatsFor($currentPayload, $now);
        $this->migrationGuard->assertAllowed($lastMigrateAt, $migrateCountLast90Days, $requesterCertId, $originalIssuerCertId, $now);

        $requestId ??= hash('sha256', json_encode([
            'action' => 'migrate', 'current_commitment' => $currentPayload->commitment(),
            'new_node_pubkey' => $newNodePubkey, 'reason_code' => $reasonCode,
            'issuer_pubkey' => $key->publicKeyHex, 'tip_hash' => $tip->event_hash,
        ]));

        return $this->publishIssuerEvent($requestId, IssuerEvent::ACTION_MIGRATE, $key, fn () => IssuerEventBuilder::buildMigrate(
            $tip, $currentPayload, $newNodePubkey, $reasonCode, $now,
        ));
    }

    private function requireTip(UnlockedKey $key): StoredIssuerEvent
    {
        $tip = $this->store->tipFor($key->publicKeyHex);
        if ($tip === null) {
            throw new RuntimeException('Tak ada tip IssuerEvent lokal utk pubkey ini — jalankan license:issue dulu sebelum renew/revoke/migrate.');
        }

        return $tip;
    }

    /**
     * Telusuri balik `replaces_commitment` LicensePayload (via
     * `license_bundle_vault`) sampai payload_type=issue, utk menentukan
     * issuer_cert_id penerbit ASLI license ini + statistik migrate 90 hari
     * terakhir — input `MigrationGuard::assertAllowed()`.
     *
     * @return array{0: string, 1: ?int, 2: int}
     */
    private function migrationStatsFor(LicensePayload $currentPayload, int $now): array
    {
        $byCommitment = [];
        foreach (LicenseBundleVaultRecord::query()->where('license_id', $currentPayload->licenseId)->get() as $row) {
            $byCommitment[$row->license_commitment] = $row->payload;
        }

        $current = $currentPayload->toArray();
        $guard = 0;
        while (($current['replaces_commitment'] ?? null) !== null && $guard < 500) {
            $prev = $byCommitment[$current['replaces_commitment']] ?? null;
            if ($prev === null) {
                break;
            }
            $current = $prev;
            $guard++;
        }

        if (($current['payload_type'] ?? null) !== LicensePayload::TYPE_ISSUE) {
            throw new RuntimeException("Tak bisa menelusuri payload_type=issue asal license {$currentPayload->licenseId} — license_bundle_vault tak lengkap (chain putus).");
        }

        $issueCommitment = LicensePayload::fromArray($current)->commitment();
        $issueRow = StoredIssuerEvent::query()->where('license_commitment', $issueCommitment)->first();
        if ($issueRow === null) {
            throw new RuntimeException("IssuerEvent action=issue utk license {$currentPayload->licenseId} tak ditemukan lokal (license_commitment {$issueCommitment}).");
        }

        $commitments = array_values(array_unique([...array_keys($byCommitment), $currentPayload->commitment()]));

        $migrateRows = StoredIssuerEvent::query()
            ->whereIn('license_commitment', $commitments)
            ->where('action', IssuerEvent::ACTION_MIGRATE)
            ->get();

        $lastMigrateAt = $migrateRows->max('issued_at');
        $migrateCountLast90Days = $migrateRows->filter(fn (StoredIssuerEvent $r) => $r->issued_at >= $now - 90 * 86400)->count();

        return [$issueRow->issuer_cert_id, $lastMigrateAt !== null ? (int) $lastMigrateAt : null, $migrateCountLast90Days];
    }

    /** @return array{event: IssuerEvent, payload: ?LicensePayload} */
    private function publishIssuerEvent(string $requestId, string $action, UnlockedKey $key, callable $build): array
    {
        $existing = $this->journal->find($requestId);

        if ($existing !== null && $existing->status === 'published') {
            $stored = StoredIssuerEvent::query()->find($existing->event_hash);
            if ($stored === null) {
                throw new RuntimeException("Journal {$requestId} berstatus published tapi event {$existing->event_hash} hilang dari store lokal.");
            }

            $payloadArray = $existing->unsigned_payload['payload'] ?? null;

            return [
                'event' => $stored->toIssuerEvent(),
                'payload' => $payloadArray !== null ? LicensePayload::fromArray($payloadArray) : null,
            ];
        }

        if ($existing !== null) {
            // Retry pasca-crash: replay dari journal, JANGAN panggil $build() lagi (tip/salt bisa berbeda).
            $event = IssuerEventBuilder::fromUnsignedPayload($existing->unsigned_payload['event']);
            $payload = isset($existing->unsigned_payload['payload']) ? LicensePayload::fromArray($existing->unsigned_payload['payload']) : null;
        } else {
            ['event' => $event, 'payload' => $payload] = $build();
            $this->journal->remember(
                $requestId, 'issuer-event', $action,
                ['event' => $event->payload(), 'payload' => $payload->toArray()],
                $event->eventHash(),
            );
        }

        $signature = $key->sign($event->signingBytes());
        $signedEvent = $event->withSignature($signature);

        $result = $this->issuerPipeline->ingest($signedEvent);
        if ($result->outcome === IngestOutcome::Invalid) {
            throw new RuntimeException("IssuerEvent request {$requestId} ditolak pipeline ingest lokal: {$result->reason}");
        }
        if ($result->outcome === IngestOutcome::Quarantined) {
            throw new RuntimeException("IssuerEvent request {$requestId} di-quarantine pipeline ingest lokal (missing_refs: {$result->reason}) — periksa cert/authorization_refs.");
        }

        // Payload privat yang BARU SAJA kita terbitkan wajib punya rumah durable.
        // Sebelumnya `license_bundle_vault` HANYA ditulis `LicenseBundleImporter`
        // (sisi penerima) — akibatnya node penerbit tak pernah menyimpan payload
        // miliknya sendiri, dan renew/revoke/migrate (yang menerima
        // `LicensePayload` sebagai argumen) mustahil dilakukan tanpa operator
        // menyodorkan file JSON manual. Lebih halus lagi: `migrationStatsFor()`
        // menelusuri rantai `replaces_commitment` LEWAT vault ini, jadi tanpa
        // penulisan di sini migrate selalu gagal "chain putus" untuk lisensi
        // yang kita terbitkan sendiri.
        //
        // Journal TIDAK bisa menggantikan peran ini: entri journal dikunci
        // `request_id` dan tak terindeks per `license_id`, sedangkan penelusuran
        // rantai butuh lookup by commitment.
        $this->rememberPayload($payload);

        $feedId = LicenseTopic::feedId(DomainSeparation::NETWORK_ID);
        $this->p2p->feedSubscribe($feedId);
        $this->p2p->feedAppend($feedId, LicenseTopic::APP, WireCodec::encodeIssuerEvent($signedEvent));

        $this->journal->markPublished($requestId);

        return ['event' => $signedEvent, 'payload' => $payload];
    }

    /** Idempoten by `license_commitment` (primary key) — pola sama `LicenseBundleImporter`. */
    private function rememberPayload(?LicensePayload $payload): void
    {
        if ($payload === null) {
            return;
        }

        LicenseBundleVaultRecord::query()->updateOrCreate(
            ['license_commitment' => $payload->commitment()],
            ['license_id' => $payload->licenseId, 'payload' => $payload->toArray()],
        );
    }

    /**
     * Semua `LicensePayload` privat milik satu `license_id` yang dipegang node
     * ini, terbaru dulu (rantai renew/migrate/revoke ikut). Dipakai pemanggil
     * yang perlu payload TERKINI sebagai argumen renew/revoke/migrate —
     * mencegah tiap controller menulis query vault sendiri-sendiri.
     *
     * @return LicensePayload[]
     */
    public function payloadsFor(string $licenseId): array
    {
        $payloads = LicenseBundleVaultRecord::query()
            ->where('license_id', $licenseId)
            ->get()
            ->map(fn (LicenseBundleVaultRecord $row) => LicensePayload::fromArray($row->payload))
            ->all();

        // Urutan penerbitan tak bisa disimpulkan dari tabel vault (tak punya
        // kolom waktu yang bermakna), jadi diurutkan lewat IssuerEvent-nya.
        $sequenceByCommitment = StoredIssuerEvent::query()
            ->whereIn('license_commitment', array_map(fn (LicensePayload $p) => $p->commitment(), $payloads))
            ->pluck('sequence', 'license_commitment');

        usort($payloads, fn (LicensePayload $a, LicensePayload $b) => ($sequenceByCommitment[$b->commitment()] ?? 0) <=> ($sequenceByCommitment[$a->commitment()] ?? 0));

        return $payloads;
    }

    /** Payload TERKINI (tip rantai) utk `license_id` — null kalau node ini tak memegangnya. */
    public function currentPayloadFor(string $licenseId): ?LicensePayload
    {
        return $this->payloadsFor($licenseId)[0] ?? null;
    }
}
