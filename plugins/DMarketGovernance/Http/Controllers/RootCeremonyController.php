<?php

namespace App\Plugins\DMarketGovernance\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\RootPolicyStore;
use DLabs\DMarketLicensingKit\Issuance\AuthorityEventBuilder;
use DLabs\DMarketLicensingKit\Issuance\IssuanceJournal;
use DLabs\DMarketLicensingKit\Issuance\Models\JournalEntry;
use DLabs\DMarketLicensingKit\Issuance\RootCeremonyDraft;
use DLabs\DMarketLicensingKit\Issuance\RootCeremonyPublisher;
use DLabs\DMarketLicensingKit\KeyVault\RootCeremonyAggregator;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Support\Str;
use RuntimeException;

/**
 * Orkestrasi root ceremony via HTTP — TIDAK PERNAH menandatangani apa pun di
 * sini (root private key tak pernah masuk browser/server). Endpoint ini
 * cuma wrapper HTTP di atas service package yang sama dipakai command CLI
 * `governance:root:draft/sign-share/aggregate-publish` (lihat
 * docs/00-reference/60-licensing.md § Root Ceremony Orchestration).
 * Signing tetap lewat `governance:root:sign-share {request-id} {holder}` di
 * terminal — hasilnya (JSON {key_id,signature}) diimpor lewat endpoint
 * `storeSignature` di sini.
 */
class RootCeremonyController extends Controller
{
    private const array DRAFTABLE_ACTIONS = [
        AuthorityEvent::ACTION_CERT_ISSUE,
        AuthorityEvent::ACTION_CERT_REVOKE,
        AuthorityEvent::ACTION_CASCADE_REVOKE,
    ];

    public function __construct(
        private readonly RootCeremonyDraft $draft,
        private readonly IssuanceJournal $journal,
        private readonly RootCeremonyPublisher $publisher,
        private readonly RootPolicyStore $rootPolicyStore,
    ) {}

    public function index(): JsonResponse
    {
        return response()->json([
            'proposals' => $this->journal->all()->map(fn (JournalEntry $entry) => $this->present($entry))->values(),
        ]);
    }

    public function show(string $requestId): JsonResponse
    {
        $entry = $this->journal->find($requestId);
        if ($entry === null) {
            return response()->json(['message' => "Proposal {$requestId} tidak ditemukan."], 404);
        }

        return response()->json($this->present($entry));
    }

    public function store(Request $request): JsonResponse
    {
        $data = $request->validate([
            'action' => 'required|string',
            'payload' => 'required|array',
        ]);

        if (! in_array($data['action'], self::DRAFTABLE_ACTIONS, true)) {
            return response()->json([
                'message' => "action '{$data['action']}' tak didukung lewat UI (harus salah satu dari: ".implode(', ', self::DRAFTABLE_ACTIONS).'). root-rotate butuh dual-threshold yang belum di-wire ke backend — tetap lewat CLI governance:root:draft manual kalau sudah siap.',
            ], 422);
        }

        if ($data['action'] === AuthorityEvent::ACTION_CERT_ISSUE) {
            $rootSignatures = $data['payload']['cert']['root_signatures'] ?? null;
            if (! is_array($rootSignatures)) {
                return response()->json([
                    'message' => 'payload.cert.root_signatures wajib ada — cert struct wajib sudah ditandatangani root sebelum dibungkus jadi governance event (siapkan offline, lihat dokumentasi).',
                ], 422);
            }
        }

        $entry = $this->draft->draft($data['action'], $data['payload'], (string) Str::uuid());

        return response()->json($this->present($entry), 201);
    }

    public function storeSignature(Request $request, string $requestId): JsonResponse
    {
        $data = $request->validate([
            'key_id' => 'required|string',
            'signature' => 'required|string',
        ]);

        $entry = $this->journal->find($requestId);
        if ($entry === null) {
            return response()->json(['message' => "Proposal {$requestId} tidak ditemukan."], 404);
        }

        if ($entry->status === 'published') {
            return response()->json(['message' => "Proposal {$requestId} sudah published — tak bisa impor signature lagi."], 409);
        }

        $policy = $this->rootPolicyStore->current();
        $unsigned = AuthorityEventBuilder::fromUnsignedPayload($entry->unsigned_payload['event']);

        $merged = array_merge($entry->collected_signatures ?? [], [$data]);
        $aggregated = RootCeremonyAggregator::aggregate($merged, $policy->rootKeys, $unsigned->signingBytes());

        $beforeCount = count($entry->collected_signatures ?? []);
        $entry = $this->journal->addSignatures($requestId, $aggregated);

        $accepted = count($aggregated) > $beforeCount;

        return response()->json([
            ...$this->present($entry),
            'signature_accepted' => $accepted,
        ], $accepted ? 200 : 422);
    }

    public function apply(string $requestId): JsonResponse
    {
        $entry = $this->journal->find($requestId);
        if ($entry === null) {
            return response()->json(['message' => "Proposal {$requestId} tidak ditemukan."], 404);
        }

        $policy = $this->rootPolicyStore->current();

        try {
            $event = $this->publisher->publish($requestId, $entry->collected_signatures ?? [], $policy);
        } catch (RuntimeException $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json([
            'event_id' => $event->eventId,
            'event_hash' => $event->eventHash(),
            'proposal' => $this->present($this->journal->find($requestId)),
        ]);
    }

    /**
     * List cert (`operational-signer`/`reseller`) yang aktif di ledger governance
     * — sumber data select `cert_id` di form Revoke, ganti free-text yang gampang
     * typo. Cakupan SENGAJA dibatasi ke `cert-revoke` per-cert_id — `cascade-revoke`
     * (mode `all`, match by product_scope, bukan cert_id spesifik) tak dihitung
     * di sini, known limitation.
     */
    public function activeCerts(): JsonResponse
    {
        $issued = StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_CERT_ISSUE)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get();

        $revokedCertIds = StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_CERT_REVOKE)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->pluck('payload.cert_id')
            ->filter()
            ->all();

        $certs = $issued
            ->reject(fn (StoredAuthorityEvent $row) => in_array($row->payload['cert']['cert_id'] ?? null, $revokedCertIds, true))
            ->map(fn (StoredAuthorityEvent $row) => [
                'cert_id' => $row->payload['cert']['cert_id'] ?? null,
                'cert_type' => $row->payload['cert_type'] ?? null,
                'holder_pubkey' => $row->payload['cert']['holder_pubkey'] ?? $row->payload['cert']['reseller_pubkey'] ?? null,
                'not_after' => $row->payload['cert']['not_after'] ?? null,
            ])
            ->values();

        return response()->json(['certs' => $certs]);
    }

    public function destroy(string $requestId): JsonResponse
    {
        try {
            $this->journal->cancel($requestId);
        } catch (RuntimeException $e) {
            $status = str_contains($e->getMessage(), 'tidak ditemukan') ? 404 : 409;

            return response()->json(['message' => $e->getMessage()], $status);
        }

        return response()->json(status: 204);
    }

    private function present(JournalEntry $entry): array
    {
        $policy = $this->rootPolicyStore->current();

        return [
            'request_id' => $entry->request_id,
            'action' => $entry->action,
            'status' => $entry->status,
            'event_hash' => $entry->event_hash,
            'unsigned_payload' => $entry->unsigned_payload,
            'collected_signatures' => $entry->collected_signatures ?? [],
            'threshold' => $policy->threshold,
            'root_keys' => $policy->rootKeys,
            'created_at' => $entry->created_at,
        ];
    }
}
