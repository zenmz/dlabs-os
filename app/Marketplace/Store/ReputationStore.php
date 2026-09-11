<?php

namespace App\Marketplace\Store;

use App\Marketplace\Reputation\TradeReceipt;
use App\Marketplace\Store\Models\StoredTradeReceipt;
use Illuminate\Database\QueryException;

/**
 * Simpanan kesaksian transaksi.
 *
 * Berbeda dari `ListingStore` yang append-only per-versi: di sini satu kesaksian
 * adalah SATU baris seumur hidupnya. Counter-signature yang menyusul bukan objek
 * baru — ia melengkapi baris yang sama (content hash tak berubah karena tanda tangan
 * tak ikut di-hash).
 */
final class ReputationStore
{
    /**
     * Simpan/lengkapi satu kesaksian.
     *
     * @return bool false kalau ditolak unique `(order_ref_hash, witness)` — yaitu
     *              penyaksi yang sama mencoba bersaksi dua kali atas satu transaksi
     */
    public function put(TradeReceipt $receipt, int $now, ?int $awaitingSince = null): bool
    {
        $existing = StoredTradeReceipt::query()->whereKey($receipt->contentHash())->first();

        if ($existing !== null) {
            // Satu-satunya perubahan sah pada baris yang sudah ada: pengakuan menyusul.
            if ($receipt->isCountersigned() && ! $existing->has_countersignature) {
                $existing->update([
                    'has_countersignature' => true,
                    'awaiting_since' => null,
                    'payload_json' => $receipt->toArray(),
                ]);
            }

            return true;
        }

        try {
            StoredTradeReceipt::fromReceipt($receipt, $now, $awaitingSince)->save();
        } catch (QueryException) {
            return false;
        }

        return true;
    }

    public function byReceiptId(string $receiptId): ?StoredTradeReceipt
    {
        return StoredTradeReceipt::query()->where('receipt_id', $receiptId)->first();
    }

    public function byContentHash(string $contentHash): ?StoredTradeReceipt
    {
        return StoredTradeReceipt::query()->whereKey($contentHash)->first();
    }

    public function forOrderRef(string $orderRefHash, string $witnessEndpointId): ?StoredTradeReceipt
    {
        return StoredTradeReceipt::query()
            ->where('order_ref_hash', $orderRefHash)
            ->where('witness_endpoint_id', $witnessEndpointId)
            ->first();
    }

    /** @return StoredTradeReceipt[] kesaksian TENTANG satu pihak */
    public function about(string $subjectEndpointId): array
    {
        return StoredTradeReceipt::query()
            ->where('subject_endpoint_id', $subjectEndpointId)
            ->orderByDesc('completed_at')
            ->get()
            ->all();
    }

    /** @return StoredTradeReceipt[] kesaksian yang DITERBITKAN node ini */
    public function issuedBy(string $witnessEndpointId): array
    {
        return StoredTradeReceipt::query()
            ->where('witness_endpoint_id', $witnessEndpointId)
            ->orderByDesc('completed_at')
            ->get()
            ->all();
    }
}
