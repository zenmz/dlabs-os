<?php

namespace App\Licensing\Verifier;

use App\Licensing\Cert\ResellerCert;
use App\Licensing\Governance\QuotaTopup;
use App\Licensing\License\IssuerEvent;

/** Reseller quota: effective = base + unique valid topups; issue consumes 1 unit, renew/migrate/revoke neither consume nor refund. */
final class QuotaVerifier
{
    /**
     * @param  QuotaTopup[]  $topups  all QuotaTopups whose authorization_refs reference this cert
     */
    public static function effectiveQuota(ResellerCert $cert, array $topups): int
    {
        $seenTopupIds = [];
        $sum = 0;

        foreach ($topups as $topup) {
            if ($topup->resellerCertId !== $cert->certId) {
                continue;
            }

            if (isset($seenTopupIds[$topup->topupId])) {
                continue; // idempoten: duplicate ref tak dihitung dua kali
            }

            $seenTopupIds[$topup->topupId] = true;
            $sum += $topup->additionalQuota;
        }

        return $cert->baseQuota + $sum;
    }

    /** `issue` must raise issue_counter by exactly 1 within quota; other actions keep it unchanged. */
    public static function isIssueCounterTransitionValid(int $previousIssueCounter, IssuerEvent $event, int $effectiveQuota): bool
    {
        if ($event->action === IssuerEvent::ACTION_ISSUE) {
            return $event->issueCounter === $previousIssueCounter + 1
                && $event->issueCounter <= $effectiveQuota;
        }

        return $event->issueCounter === $previousIssueCounter;
    }
}
