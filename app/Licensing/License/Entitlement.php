<?php

namespace App\Licensing\License;

/** Hasil LicenseFold::fold() — status entitlement final untuk satu license_id. */
final readonly class Entitlement
{
    /** Pencabutan yang dikenali dari event publik saja — alasannya ada di payload privat yang belum tiba. */
    public const string REASON_REVOKED_FEED_ONLY = 'revoked-feed-only';

    public function __construct(
        public EntitlementState $state,
        public ?string $licenseId = null,
        public ?string $productId = null,
        public ?string $kind = null,
        public ?string $nodePubkey = null,
        public ?int $effectiveExpiry = null,
        public ?string $reasonCode = null,
    ) {}

    public static function absent(): self
    {
        return new self(EntitlementState::Absent);
    }

    public static function active(string $licenseId, string $productId, string $kind, ?string $nodePubkey, ?int $effectiveExpiry): self
    {
        return new self(EntitlementState::Active, $licenseId, $productId, $kind, $nodePubkey, $effectiveExpiry);
    }

    public static function expired(string $licenseId, string $productId, ?string $nodePubkey, ?int $effectiveExpiry): self
    {
        return new self(EntitlementState::Expired, $licenseId, $productId, LicensePayload::KIND_SUBSCRIPTION, $nodePubkey, $effectiveExpiry);
    }

    public static function revoked(string $licenseId, string $productId, ?string $reasonCode): self
    {
        return new self(EntitlementState::Revoked, $licenseId, $productId, reasonCode: $reasonCode);
    }

    public static function quarantined(string $licenseId, string $productId): self
    {
        return new self(EntitlementState::Quarantined, $licenseId, $productId, reasonCode: 'license-level-fork');
    }

    public function isActive(): bool
    {
        return $this->state === EntitlementState::Active;
    }

    /** Device-binding: satu entitlement aktif -> tepat satu node_pubkey (05-design-invariants.md). */
    public function isValidForNode(string $actualNodePubkey): bool
    {
        if (! $this->isActive()) {
            return false;
        }

        return $this->nodePubkey === null || $this->nodePubkey === $actualNodePubkey;
    }
}
