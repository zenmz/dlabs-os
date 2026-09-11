<?php

namespace App\Plugins\DMarketResellerAdmin\Console\Commands;

use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\Issuance\GovernanceIssuanceService;
use Illuminate\Console\Command;
use InvalidArgumentException;
use RuntimeException;

/**
 * `reseller:cascade-revoke` — admin cabut cert reseller + (opsional)
 * descendants-nya, jalur signer-authored (mode `none`/`from_issue_counter`).
 * mode=all HANYA sah via root ceremony (`governance:root:*`) — ditolak
 * eksplisit oleh GovernanceIssuanceService, ditangkap di sini dgn pesan
 * jelas, bukan dibiarkan crash generic.
 */
class ResellerCascadeRevokeCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'reseller:cascade-revoke
        {reseller-cert-id : cert_id reseller yang dicabut}
        {mode : none|from_issue_counter (mode=all ditolak, wajib governance:root:*)}
        {--from-issue-counter= : wajib utk mode=from_issue_counter}
        {--product-scope=* : batasi scope produk yang dicabut (opsional, boleh diulang)}
        {--reason= : reason_code (WAJIB)}
        {--role= : kosongkan supaya lokasi key diturunkan dari --cert-id}
        {--cert-id= : issuer_cert_id (cert_id admin) milik key ini (WAJIB)}
        {--request-id= : idempotency key eksplisit, default hash argumen}';

    protected $description = 'Cabut cert reseller + descendants (AuthorityEvent action=cascade-revoke, jalur signer-authored)';

    public function handle(GovernanceIssuanceService $service): int
    {
        $adminCertId = $this->option('cert-id');
        if ($adminCertId === null || $adminCertId === '') {
            $this->error('--cert-id wajib diisi (cert_id admin, tak ada auto-resolve dari pubkey key yang di-unlock).');

            return self::FAILURE;
        }

        $reason = $this->option('reason');
        if ($reason === null || $reason === '') {
            $this->error('--reason wajib diisi.');

            return self::FAILURE;
        }

        $mode = $this->argument('mode');

        $fromIssueCounterOption = $this->option('from-issue-counter');
        $fromIssueCounter = $fromIssueCounterOption !== null ? (int) $fromIssueCounterOption : null;

        if ($mode === 'from_issue_counter' && $fromIssueCounter === null) {
            $this->error('--from-issue-counter wajib diisi utk mode=from_issue_counter.');

            return self::FAILURE;
        }

        $productScope = $this->option('product-scope');
        $productScope = $productScope === [] ? null : $productScope;

        $now = time();

        try {
            $key = $this->unlockSigningKey($this->option('role'), $adminCertId, CertResolver::TYPE_OPERATIONAL_SIGNER, $now);
        } catch (RuntimeException) {
            return self::FAILURE;
        }

        try {
            $event = $service->cascadeRevoke(
                resellerCertId: $this->argument('reseller-cert-id'),
                mode: $mode,
                fromIssueCounter: $fromIssueCounter,
                productScope: $productScope,
                reasonCode: $reason,
                adminKey: $key,
                adminCertId: $adminCertId,
                now: $now,
                requestId: $this->option('request-id'),
            );
        } catch (InvalidArgumentException $e) {
            if ($mode === 'all') {
                $this->error('mode=all wajib root ceremony — jalur signer-authored tunggal ditolak by design. Pakai: php artisan governance:root:draft cascade-revoke --payload-file=...');
            } else {
                $this->error("Gagal cascade-revoke: {$e->getMessage()}");
            }

            return self::FAILURE;
        } catch (\Throwable $e) {
            $this->error("Gagal cascade-revoke: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("AuthorityEvent cascade-revoke diterbitkan: event_id={$event->eventId} event_hash={$event->eventHash()}");

        return self::SUCCESS;
    }
}
