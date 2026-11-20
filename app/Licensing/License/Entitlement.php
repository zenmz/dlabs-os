<?php

namespace App\Licensing\License;

/** Result of LicenseFold::fold(): final entitlement state for one license_id. */
final readonly class Entitlement
{
    /** Revocation seen from a public event only; its reason is in a private payload that has not arrived. */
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

    /** Device binding: an active entitlement maps to exactly one node_pubkey. */
    public function isValidForNode(string $actualNodePubkey): bool
    {
        if (! $this->isActive()) {
            return false;
        }

        return $this->nodePubkey === null || $this->nodePubkey === $actualNodePubkey;
    }
}
