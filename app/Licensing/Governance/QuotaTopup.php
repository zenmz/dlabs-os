<?php

namespace App\Licensing\Governance;

/**
 * Payload top-up kuota reseller — dibawa DI DALAM AuthorityEvent
 * (action=quota-topup), bukan objek signed berdiri sendiri.
 * Immutable & idempoten berdasarkan topup_id (25-reseller-delegation.md).
 */
final readonly class QuotaTopup
{
    public const string REASON_PREPAID_CREDIT = 'prepaid-credit';

    public const string REASON_CORRECTION = 'correction';

    public const string REASON_PROMOTION = 'promotion';

    public function __construct(
        public string $topupId,
        public string $resellerCertId,
        public int $additionalQuota,
        public int $issuedAt,
        public string $reasonCode,
    ) {}

    public function toArray(): array
    {
        return [
            'topup_id' => $this->topupId,
            'reseller_cert_id' => $this->resellerCertId,
            'additional_quota' => $this->additionalQuota,
            'issued_at' => $this->issuedAt,
            'reason_code' => $this->reasonCode,
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            topupId: $data['topup_id'],
            resellerCertId: $data['reseller_cert_id'],
            additionalQuota: $data['additional_quota'],
            issuedAt: $data['issued_at'],
            reasonCode: $data['reason_code'],
        );
    }
}
