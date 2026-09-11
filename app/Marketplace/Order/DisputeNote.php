<?php

namespace App\Marketplace\Order;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/**
 * Catatan sengketa bertanda tangan — **dicatat, bukan diputus**
 * (52-marketplace/10-fulfillment-and-disputes.md §4).
 *
 * Sistem tak menahan dana (tak ada dana yang lewat), tak membatalkan, dan tak
 * menentukan siapa yang benar. Yang bisa dilakukan cuma: satu pihak membuka
 * (`kind: open`), lawan boleh menanggapi (`kind: response`), dan kalau tak sepakat
 * sengketa **tetap terbuka** — itu sendiri sinyal reputasi.
 *
 * Teks keluhan TIDAK ikut objek, hanya `note_hash`-nya. Isinya dikirim ke lawan
 * lewat mailbox. Alasannya sama dengan `TradeReceipt` nanti: objek sengketa bisa
 * berumur panjang dan dirujuk, jadi ia tak boleh jadi kanal penyebaran teks bebas
 * (yang gampang berisi PII atau tuduhan yang tak bisa dicabut).
 */
final readonly class DisputeNote extends SignedStruct
{
    public const string KIND_OPEN = 'open';

    public const string KIND_RESPONSE = 'response';

    public const string REASON_TIDAK_SAMPAI = 'tidak-sampai';

    public const string REASON_TIDAK_SESUAI = 'tidak-sesuai';

    public const string REASON_RUSAK = 'rusak';

    public const string REASON_LAINNYA = 'lainnya';

    public const array KNOWN_REASONS = [
        self::REASON_TIDAK_SAMPAI, self::REASON_TIDAK_SESUAI,
        self::REASON_RUSAK, self::REASON_LAINNYA,
    ];

    public function __construct(
        public string $networkId,
        public string $orderId,
        public string $kind,
        public string $byRole,       // buyer|seller — peran penerbitnya
        public string $reasonCode,
        public ?string $noteHash,
        public int $openedAt,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_DISPUTE_NOTE;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'order_id' => $this->orderId,
            'kind' => $this->kind,
            'by_role' => $this->byRole,
            'reason_code' => $this->reasonCode,
            'note_hash' => $this->noteHash,
            'opened_at' => $this->openedAt,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->orderId, $this->kind, $this->byRole,
            $this->reasonCode, $this->noteHash, $this->openedAt, $signature, $this->schemaVersion,
        );
    }

    public function toArray(): array
    {
        return [...$this->payload(), 'signature' => $this->signature];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            networkId: $data['network_id'],
            orderId: $data['order_id'],
            kind: $data['kind'],
            byRole: $data['by_role'],
            reasonCode: $data['reason_code'],
            noteHash: $data['note_hash'] ?? null,
            openedAt: (int) $data['opened_at'],
            signature: $data['signature'] ?? '',
            schemaVersion: (int) $data['schema_version'],
        );
    }
}
