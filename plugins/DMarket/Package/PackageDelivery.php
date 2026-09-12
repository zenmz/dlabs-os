<?php

namespace App\Plugins\DMarket\Package;

use App\Commerce\Order\Models\OrderRecord;

/**
 * Catatan pengiriman BYTE artifact untuk satu order, disimpan di kolom
 * `fulfillment_json` milik order (pola patch-bag yang sudah dipakai vertikal
 * barang, lihat `MarketplaceOrderService::patchFulfillment()`).
 *
 * SENGAJA bukan status order baru. `40-package-delivery.md` §"Failure/idempotency"
 * sempat menyebut status `license_delivered`/`package_pending`, tapi string itu tak
 * pernah ada di mesin status mana pun — dan menambah status ke state machine order
 * hanya untuk menandai "byte-nya sudah sampai atau belum" mencampur dua hal yang
 * berbeda: order SELESAI begitu lisensi terkirim (itu yang dibayar), sedangkan byte
 * artifact adalah kenyamanan yang boleh menyusul kapan saja tanpa mengubah keabsahan
 * transaksi. Order yang byte-nya gagal ditarik tetap order yang lunas dan berlisensi.
 */
final readonly class PackageDelivery
{
    public const KEY = 'package';

    public const STATE_PENDING = 'pending';

    public const STATE_VERIFIED = 'verified';

    public const STATE_FAILED = 'failed';

    /** @param string[] $attempts */
    public function __construct(
        public string $state,
        /** Kegagalannya layak dicoba lagi nanti (sumber tak terjangkau), bukan vonis. */
        public bool $retryable = false,
        public ?string $releaseId = null,
        public ?string $artifactHash = null,
        public ?string $version = null,
        public ?string $reason = null,
        public ?string $source = null,
        public array $attempts = [],
        public ?int $updatedAt = null,
    ) {}

    public function toArray(): array
    {
        return [
            'state' => $this->state,
            'retryable' => $this->retryable,
            'release_id' => $this->releaseId,
            'artifact_hash' => $this->artifactHash,
            'version' => $this->version,
            'reason' => $this->reason,
            'source' => $this->source,
            'attempts' => array_values($this->attempts),
            'updated_at' => $this->updatedAt,
        ];
    }

    public static function fromArray(?array $data): ?self
    {
        if (! is_array($data) || ! isset($data['state'])) {
            return null;
        }

        return new self(
            state: (string) $data['state'],
            retryable: (bool) ($data['retryable'] ?? false),
            releaseId: $data['release_id'] ?? null,
            artifactHash: $data['artifact_hash'] ?? null,
            version: $data['version'] ?? null,
            reason: $data['reason'] ?? null,
            source: $data['source'] ?? null,
            attempts: (array) ($data['attempts'] ?? []),
            updatedAt: isset($data['updated_at']) ? (int) $data['updated_at'] : null,
        );
    }

    /** Baca catatan pengiriman dari sebuah order (null kalau belum pernah dicoba). */
    public static function of(OrderRecord $record): ?self
    {
        return self::fromArray(((array) ($record->fulfillment_json ?? []))[self::KEY] ?? null);
    }

    /**
     * Tulis catatan ke order tanpa menghapus isi `fulfillment_json` yang lain —
     * satu kolom ini dipakai bersama oleh hal-hal lain di masa depan, jadi
     * menimpanya bulat-bulat akan membuang data milik pihak lain.
     */
    public function writeTo(OrderRecord $record): void
    {
        $record->update([
            'fulfillment_json' => [
                ...(array) ($record->fulfillment_json ?? []),
                self::KEY => $this->toArray(),
            ],
        ]);
    }
}
