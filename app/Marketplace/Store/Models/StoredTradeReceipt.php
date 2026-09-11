<?php

namespace App\Marketplace\Store\Models;

use App\Marketplace\Reputation\ReputationLimits;
use App\Marketplace\Reputation\TradeReceipt;
use Illuminate\Database\Eloquent\Model;

/** Baris `dmarket_trade_receipts` — lihat migration-nya untuk rasional skema. */
class StoredTradeReceipt extends Model
{
    protected $table = 'dmarket_trade_receipts';

    protected $primaryKey = 'content_hash';

    public $incrementing = false;

    protected $keyType = 'string';

    protected $guarded = [];

    protected function casts(): array
    {
        return ['payload_json' => 'array', 'has_countersignature' => 'boolean'];
    }

    public static function fromReceipt(TradeReceipt $receipt, int $now, ?int $awaitingSince = null): self
    {
        return new self([
            'content_hash' => $receipt->contentHash(),
            'receipt_id' => $receipt->receiptId,
            'order_ref_hash' => $receipt->orderRefHash,
            'witness_endpoint_id' => $receipt->witnessEndpointId,
            'subject_endpoint_id' => $receipt->subjectEndpointId,
            'role' => $receipt->role,
            'outcome' => $receipt->outcome,
            'rating' => $receipt->rating,
            'has_countersignature' => $receipt->isCountersigned(),
            'awaiting_since' => $receipt->isCountersigned() ? null : $awaitingSince,
            'completed_at' => $receipt->completedAt,
            'payload_json' => $receipt->toArray(),
            'received_at' => $now,
        ]);
    }

    public function toReceipt(): TradeReceipt
    {
        return TradeReceipt::fromArray($this->payload_json);
    }

    /**
     * Kesaksian sepihak yang sudah lewat masa tenggang tanpa ditanggapi. Ini
     * penanda TAMPILAN — pihak yang dinilai memang berhak tak menandatangani, dan
     * skornya tak turun karenanya; yang tak boleh adalah menyembunyikan bahwa ada
     * kesaksian yang menggantung.
     */
    public function isUnanswered(int $now): bool
    {
        return ! $this->has_countersignature
            && $this->awaiting_since !== null
            && $now - (int) $this->awaiting_since >= ReputationLimits::COUNTERSIGN_GRACE_SECS;
    }
}
