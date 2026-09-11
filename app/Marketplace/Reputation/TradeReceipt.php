<?php

namespace App\Marketplace\Reputation;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Kesaksian atas satu transaksi (38-reputation-and-trust-graph.md §2).
 *
 * **Satu payload, dua tanda tangan.** `signature` dari penyaksi (yang menilai),
 * `counterSignature` dari pihak yang dinilai. Keduanya menandatangani `payload()`
 * yang sama, jadi tak perlu struktur kedua: yang berbeda cuma kunci pemeriksanya.
 *
 * Arti dua tanda tangan itu **bukan** "kami sepakat soal nilainya", melainkan "kami
 * berdua mengakui transaksi ini terjadi". Nilai/rating tetap pendapat penyaksi.
 *
 * Batas yang harus dinyatakan terbuka: pihak yang dinilai bisa **menolak** ikut
 * menandatangani kesaksian buruk. Sistem tak bisa memaksanya, dan tak berpura-pura
 * bisa — receipt sepihak tetap disimpan & ditampilkan sebagai KLAIM (berbobot 0),
 * dan kalau tak ditanggapi sampai lewat masa tenggang, penggantungannya ikut
 * terlihat (`ReputationLimits::COUNTERSIGN_GRACE_SECS`).
 *
 * Teks ulasan TIDAK pernah ikut objek — hanya `note_hash`. Alasannya sama dengan
 * `DisputeNote`: objek reputasi berumur panjang dan dirujuk banyak pihak, jadi ia
 * tak boleh jadi kanal penyebaran teks bebas.
 */
final readonly class TradeReceipt extends SignedStruct
{
    public const string OUTCOME_COMPLETED = 'completed';

    public const string OUTCOME_DISPUTED = 'disputed';

    public const string OUTCOME_CANCELLED = 'cancelled';

    public const array KNOWN_OUTCOMES = [self::OUTCOME_COMPLETED, self::OUTCOME_DISPUTED, self::OUTCOME_CANCELLED];

    public function __construct(
        public string $networkId,
        public string $receiptId,
        public string $orderRefHash,
        public string $witnessEndpointId,
        public string $witnessSignerPubkey,
        public string $subjectEndpointId,
        public string $subjectSignerPubkey,
        public string $role,            // peran PENYAKSI di transaksi itu: buyer|seller
        public string $outcome,
        public ?int $rating,
        public ?string $noteHash,
        public int $completedAt,
        public string $signature = '',
        public ?string $counterSignature = null,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    /**
     * Pengikat ke order nyata tanpa membocorkan order_id-nya. Kedua pihak bisa
     * menghitungnya sendiri; pihak ketiga tak bisa membalikkannya (order_id UUID).
     */
    public static function orderRefHash(string $orderId): string
    {
        return Canonical::sha256Hex('dlabsos-order-ref-v1:'.$orderId);
    }

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_TRADE_RECEIPT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'receipt_id' => $this->receiptId,
            'order_ref_hash' => $this->orderRefHash,
            'witness_endpoint_id' => $this->witnessEndpointId,
            'witness_signer_pubkey' => $this->witnessSignerPubkey,
            'subject_endpoint_id' => $this->subjectEndpointId,
            'subject_signer_pubkey' => $this->subjectSignerPubkey,
            'role' => $this->role,
            'outcome' => $this->outcome,
            'rating' => $this->rating,
            'note_hash' => $this->noteHash,
            'completed_at' => $this->completedAt,
        ];
    }

    public function isCountersigned(): bool
    {
        return $this->counterSignature !== null && $this->counterSignature !== '';
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->receiptId, $this->orderRefHash, $this->witnessEndpointId,
            $this->witnessSignerPubkey, $this->subjectEndpointId, $this->subjectSignerPubkey,
            $this->role, $this->outcome, $this->rating, $this->noteHash, $this->completedAt,
            $signature, $this->counterSignature, $this->schemaVersion,
        );
    }

    public function withCounterSignature(string $counterSignature): self
    {
        return new self(
            $this->networkId, $this->receiptId, $this->orderRefHash, $this->witnessEndpointId,
            $this->witnessSignerPubkey, $this->subjectEndpointId, $this->subjectSignerPubkey,
            $this->role, $this->outcome, $this->rating, $this->noteHash, $this->completedAt,
            $this->signature, $counterSignature, $this->schemaVersion,
        );
    }

    public function toArray(): array
    {
        return [
            ...$this->payload(),
            'signature' => $this->signature,
            'counter_signature' => $this->counterSignature,
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            networkId: $data['network_id'],
            receiptId: $data['receipt_id'],
            orderRefHash: $data['order_ref_hash'],
            witnessEndpointId: $data['witness_endpoint_id'],
            witnessSignerPubkey: $data['witness_signer_pubkey'],
            subjectEndpointId: $data['subject_endpoint_id'],
            subjectSignerPubkey: $data['subject_signer_pubkey'],
            role: $data['role'],
            outcome: $data['outcome'],
            rating: isset($data['rating']) ? (int) $data['rating'] : null,
            noteHash: $data['note_hash'] ?? null,
            completedAt: (int) $data['completed_at'],
            signature: $data['signature'] ?? '',
            counterSignature: $data['counter_signature'] ?? null,
            schemaVersion: (int) $data['schema_version'],
        );
    }
}
