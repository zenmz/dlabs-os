<?php

namespace App\Plugins\DMarketResellerAdmin\Console\Commands;

use App\Licensing\Governance\QuotaTopup;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\Issuance\GovernanceIssuanceService;
use Illuminate\Console\Command;
use RuntimeException;

/**
 * `reseller:topup` — admin otorisasi tambahan kuota reseller lain
 * (AuthorityEvent action=quota-topup, signer-authored key admin sendiri).
 */
class ResellerTopupCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'reseller:topup
        {reseller-cert-id : cert_id reseller penerima top-up}
        {amount : additional_quota (integer positif)}
        {--reason=prepaid-credit : prepaid-credit|correction|promotion}
        {--role= : kosongkan supaya lokasi key diturunkan dari --cert-id}
        {--cert-id= : issuer_cert_id (cert_id admin) milik key ini (WAJIB)}
        {--request-id= : idempotency key eksplisit, default hash argumen}';

    protected $description = 'Otorisasi top-up kuota reseller (AuthorityEvent action=quota-topup)';

    private const array ALLOWED_REASONS = [
        QuotaTopup::REASON_PREPAID_CREDIT,
        QuotaTopup::REASON_CORRECTION,
        QuotaTopup::REASON_PROMOTION,
    ];

    public function handle(GovernanceIssuanceService $service): int
    {
        $adminCertId = $this->option('cert-id');
        if ($adminCertId === null || $adminCertId === '') {
            $this->error('--cert-id wajib diisi (cert_id admin, tak ada auto-resolve dari pubkey key yang di-unlock).');

            return self::FAILURE;
        }

        $reason = $this->option('reason');
        if (! in_array($reason, self::ALLOWED_REASONS, true)) {
            $this->error('--reason tak dikenal: '.$reason.' (harus salah satu dari: '.implode(', ', self::ALLOWED_REASONS).').');

            return self::FAILURE;
        }

        $amount = (int) $this->argument('amount');
        if ($amount <= 0) {
            $this->error('amount wajib bilangan bulat positif.');

            return self::FAILURE;
        }

        $now = time();

        try {
            $key = $this->unlockSigningKey($this->option('role'), $adminCertId, CertResolver::TYPE_OPERATIONAL_SIGNER, $now);
        } catch (RuntimeException) {
            return self::FAILURE;
        }

        try {
            $event = $service->topup(
                resellerCertId: $this->argument('reseller-cert-id'),
                additionalQuota: $amount,
                reasonCode: $reason,
                adminKey: $key,
                adminCertId: $adminCertId,
                now: $now,
                requestId: $this->option('request-id'),
            );
        } catch (\Throwable $e) {
            $this->error("Gagal topup: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("AuthorityEvent quota-topup diterbitkan: event_id={$event->eventId} event_hash={$event->eventHash()}");

        return self::SUCCESS;
    }
}
