<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use DLabs\DMarketLicensingKit\Issuance\Models\JournalEntry;
use Illuminate\Database\Eloquent\Collection;
use Illuminate\Database\QueryException;
use RuntimeException;

/**
 * Write-ahead idempotency barrier (Fase 3, Langkah 1 poin 1) — dipanggil
 * SEBELUM sign, sehingga retry pasca-crash me-replay unsigned_payload yang
 * identik alih-alih menghitung ulang sequence/issue_counter dari tip yang
 * mungkin sudah bergeser.
 */
final class IssuanceJournal
{
    /** Idempoten: kalau request_id sudah ada, kembalikan row existing TANPA overwrite. */
    public function remember(string $requestId, string $objectType, string $action, array $unsignedPayload, string $eventHash): JournalEntry
    {
        $existing = $this->find($requestId);
        if ($existing !== null) {
            return $existing;
        }

        try {
            return JournalEntry::create([
                'request_id' => $requestId,
                'object_type' => $objectType,
                'action' => $action,
                'unsigned_payload' => $unsignedPayload,
                'event_hash' => $eventHash,
                'status' => 'pending',
            ]);
        } catch (QueryException $e) {
            // Race: proses lain sudah insert request_id yang sama di antara find() dan create().
            $existing = $this->find($requestId);
            if ($existing !== null) {
                return $existing;
            }

            throw $e;
        }
    }

    public function find(string $requestId): ?JournalEntry
    {
        return JournalEntry::query()->find($requestId);
    }

    public function markPublished(string $requestId): void
    {
        JournalEntry::query()->whereKey($requestId)->update(['status' => 'published']);
    }

    /** @return Collection<int, JournalEntry> */
    public function all(): Collection
    {
        return JournalEntry::query()->latest('created_at')->get();
    }

    /**
     * Replace `collected_signatures` dgn hasil BARU (sudah lolos
     * RootCeremonyAggregator::aggregate() di caller — method ini murni persist,
     * tak memvalidasi ulang).
     *
     * @param  array<int, array{key_id: string, signature: string}>  $signatures
     */
    public function addSignatures(string $requestId, array $signatures): JournalEntry
    {
        $entry = $this->find($requestId);
        if ($entry === null) {
            throw new RuntimeException("Journal request {$requestId} tidak ditemukan.");
        }

        $entry->update(['collected_signatures' => $signatures]);

        return $entry->refresh();
    }

    public function cancel(string $requestId): void
    {
        $entry = $this->find($requestId);
        if ($entry === null) {
            throw new RuntimeException("Journal request {$requestId} tidak ditemukan.");
        }

        if ($entry->status === 'published') {
            throw new RuntimeException("Journal {$requestId} sudah published — tak bisa dibatalkan.");
        }

        $entry->delete();
    }
}
