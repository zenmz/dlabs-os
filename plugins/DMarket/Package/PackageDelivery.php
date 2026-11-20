<?php

namespace App\Plugins\DMarket\Package;

use App\Commerce\Order\Models\OrderRecord;

/** Artifact byte delivery record kept in the order's `fulfillment_json`, deliberately not an order status. */
final readonly class PackageDelivery
{
    public const KEY = 'package';

    public const STATE_PENDING = 'pending';

    public const STATE_VERIFIED = 'verified';

    public const STATE_FAILED = 'failed';

    /** @param string[] $attempts */
    public function __construct(
        public string $state,
        /** Failure worth retrying later (source unreachable), not a verdict. */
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

    /** Null when no delivery was ever attempted. */
    public static function of(OrderRecord $record): ?self
    {
        return self::fromArray(((array) ($record->fulfillment_json ?? []))[self::KEY] ?? null);
    }

    // merges into `fulfillment_json`, which other writers share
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
