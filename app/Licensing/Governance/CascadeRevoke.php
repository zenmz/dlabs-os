<?php

namespace App\Licensing\Governance;

use InvalidArgumentException;

/**
 * Payload cascade-revoke reseller — dibawa DI DALAM AuthorityEvent
 * (action=cascade-revoke). 25-reseller-delegation.md:
 * - `none`: hanya cert dicabut, descendants tetap valid.
 * - `from_issue_counter:N`: revoke issue_counter >= N.
 * - `all`: semua descendants dicabut — HANYA sah via threshold root
 *   signature langsung (Capability TIDAK punya string untuk mode ini),
 *   ditegakkan oleh Verifier\ChainVerifier, bukan di sini.
 */
final readonly class CascadeRevoke
{
    public const string MODE_NONE = 'none';

    public const string MODE_FROM_ISSUE_COUNTER = 'from_issue_counter';

    public const string MODE_ALL = 'all';

    /** @param string[]|null $productScope */
    public function __construct(
        public string $resellerCertId,
        public string $mode,
        public ?int $fromIssueCounter,
        public ?array $productScope,
        public int $effectiveAt,
        public string $reasonCode,
    ) {
        if (! in_array($mode, [self::MODE_NONE, self::MODE_FROM_ISSUE_COUNTER, self::MODE_ALL], true)) {
            throw new InvalidArgumentException("CascadeRevoke mode tak dikenal: {$mode}");
        }

        if ($mode === self::MODE_FROM_ISSUE_COUNTER && $fromIssueCounter === null) {
            throw new InvalidArgumentException('from_issue_counter wajib diisi untuk mode from_issue_counter.');
        }
    }

    public function appliesTo(int $issueCounter): bool
    {
        return match ($this->mode) {
            self::MODE_NONE => false,
            self::MODE_ALL => true,
            self::MODE_FROM_ISSUE_COUNTER => $issueCounter >= $this->fromIssueCounter,
        };
    }

    public function toArray(): array
    {
        return [
            'reseller_cert_id' => $this->resellerCertId,
            'mode' => $this->mode,
            'from_issue_counter' => $this->fromIssueCounter,
            'product_scope' => $this->productScope,
            'effective_at' => $this->effectiveAt,
            'reason_code' => $this->reasonCode,
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            resellerCertId: $data['reseller_cert_id'],
            mode: $data['mode'],
            fromIssueCounter: $data['from_issue_counter'] ?? null,
            productScope: $data['product_scope'] ?? null,
            effectiveAt: $data['effective_at'],
            reasonCode: $data['reason_code'],
        );
    }
}
