<?php

namespace App\Plugins\DMarket\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Marketplace\Reputation\ReputationScorer;
use App\Marketplace\Reputation\ReputationService;
use App\Marketplace\Reputation\TradeReceipt;
use App\Marketplace\Store\Models\StoredTradeReceipt;
use App\Marketplace\Store\ReputationStore;
use App\Plugins\DMarket\Http\Controllers\Concerns\UnlocksRoleKey;
use App\Services\P2pService;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Throwable;

/**
 * Bagian **Barang** DMarket — kesaksian transaksi & skor reputasi (M4).
 *
 * `status` tiap kesaksian dikirim sudah terhitung (`penuh`/`klaim`/`menggantung`)
 * supaya UI tak menghitung ulang aturan bobot — tiga hal itu gampang dikira sama,
 * dan salah menyamakannya berarti menampilkan klaim sepihak seolah-olah bukti.
 */
class GoodsReputationController extends Controller
{
    use UnlocksRoleKey;

    public function __construct(
        private readonly ReputationService $reputation,
        private readonly ReputationScorer $scorer,
        private readonly ReputationStore $store,
        private readonly P2pService $p2p,
    ) {}

    public function index(Request $request): JsonResponse
    {
        $subject = $request->query('subject');

        $rows = $subject
            ? $this->store->about((string) $subject)
            : StoredTradeReceipt::query()->orderByDesc('completed_at')->get()->all();

        $now = time();

        return response()->json([
            'self_endpoint_id' => $this->selfEndpoint(),
            'receipts' => array_map(fn (StoredTradeReceipt $r) => $this->present($r, $now), $rows),
        ]);
    }

    public function score(string $endpointId): JsonResponse
    {
        $score = $this->scorer->scoreFor($endpointId, time());

        return response()->json([
            'subject_endpoint_id' => $score->subjectEndpointId,
            'score' => $score->score,
            'has_score' => $score->hasScore(),
            'full' => $score->full,
            'claims' => $score->claims,
            'unanswered' => $score->unanswered,
            'witnesses' => $score->witnesses,
            'caveat' => $score->caveat(),
            // Dikirim eksplisit supaya UI tak menampilkan "belum ada skor" seperti
            // peringatan bahaya (38-reputation-and-trust-graph.md §6).
            'absence_is_not_bad' => 'Belum ada skor BUKAN tanda buruk — penjual baru memang belum punya kesaksian.',
        ]);
    }

    public function issue(Request $request): JsonResponse
    {
        $data = $request->validate([
            'order_id' => 'required|string|max:120',
            'outcome' => 'required|in:'.implode(',', TradeReceipt::KNOWN_OUTCOMES),
            'rating' => 'nullable|integer|min:1|max:5',
            'note' => 'nullable|string|max:1000',
            'as' => 'required|in:buyer,seller',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockRoleKey($data['as'] === 'seller' ? KeyEnvelope::ROLE_MERCHANT : KeyEnvelope::ROLE_BUYER, $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key belum siap atau passphrase salah.'], 422);
        }

        try {
            $receipt = $this->reputation->issue(
                orderId: $data['order_id'],
                outcome: $data['outcome'],
                rating: $data['rating'] ?? null,
                noteText: $data['note'] ?? null,
                key: $key,
                now: time(),
            );
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json([
            'receipt_id' => $receipt->receiptId,
            'countersigned' => $receipt->isCountersigned(),
            'notice' => 'Bobotnya masih NOL sampai lawan transaksi ikut menandatangani — sampai itu ia tampil sebagai klaim sepihak.',
        ], 201);
    }

    public function countersign(Request $request, string $receiptId): JsonResponse
    {
        $data = $request->validate([
            'as' => 'required|in:buyer,seller',
            'passphrase' => 'required|string|min:14',
        ]);

        $key = $this->unlockRoleKey($data['as'] === 'seller' ? KeyEnvelope::ROLE_MERCHANT : KeyEnvelope::ROLE_BUYER, $data['passphrase']);
        if ($key === null) {
            return response()->json(['message' => 'Key belum siap atau passphrase salah.'], 422);
        }

        try {
            $receipt = $this->reputation->countersign($receiptId, $key, time());
        } catch (Throwable $e) {
            return response()->json(['message' => $e->getMessage()], 422);
        }

        return response()->json(['receipt_id' => $receipt->receiptId, 'countersigned' => $receipt->isCountersigned()]);
    }

    private function present(StoredTradeReceipt $row, int $now): array
    {
        return [
            'receipt_id' => $row->receipt_id,
            'status' => $row->has_countersignature ? 'penuh' : ($row->isUnanswered($now) ? 'menggantung' : 'klaim'),
            'counts_toward_score' => (bool) $row->has_countersignature,
            'outcome' => $row->outcome,
            'rating' => $row->rating,
            'witness_endpoint_id' => $row->witness_endpoint_id,
            'subject_endpoint_id' => $row->subject_endpoint_id,
            'role' => $row->role,
            'completed_at' => $row->completed_at,
            'is_mine' => $row->witness_endpoint_id === $this->selfEndpoint(),
            'about_me' => $row->subject_endpoint_id === $this->selfEndpoint(),
        ];
    }

    private function selfEndpoint(): string
    {
        try {
            return $this->p2p->endpointId();
        } catch (Throwable) {
            return '';
        }
    }
}
