<?php

namespace App\Licensing\Verifier;

use App\Licensing\Cert\ResellerCert;
use App\Licensing\Governance\QuotaTopup;
use App\Licensing\License\IssuerEvent;

/**
 * Penegakan kuota reseller (25-reseller-delegation.md):
 *   effective_quota = base_quota + Σ unique valid topups
 *   issue_counter == previous_issue_counter + 1  AND  issue_counter <= effective_quota
 * `renew`/`migrate` TIDAK konsumsi kuota; `revoke` TIDAK mengembalikan kuota.
 */
final class QuotaVerifier
{
    /**
     * @param  QuotaTopup[]  $topups  semua QuotaTopup yang authorization_refs-nya merujuk cert ini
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

    /**
     * `issue`: konsumsi 1 unit, issue_counter wajib naik tepat 1 dan tak
     * melampaui kuota efektif. `renew`/`migrate`/`revoke`: issue_counter
     * WAJIB tetap sama dengan event sebelumnya (tak konsumsi/kembalikan).
     */
    public static function isIssueCounterTransitionValid(int $previousIssueCounter, IssuerEvent $event, int $effectiveQuota): bool
    {
        if ($event->action === IssuerEvent::ACTION_ISSUE) {
            return $event->issueCounter === $previousIssueCounter + 1
                && $event->issueCounter <= $effectiveQuota;
        }

        return $event->issueCounter === $previousIssueCounter;
    }
}
