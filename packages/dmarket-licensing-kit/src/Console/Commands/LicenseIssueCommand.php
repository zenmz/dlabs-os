<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\License\LicensePayload;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\Issuance\LicenseIssuanceService;
use Illuminate\Console\Command;
use RuntimeException;

/**
 * `license:issue` — terbitkan IssuerEvent action=issue baru. Operator
 * tooling (admin/reseller), BUKAN buyer (00-overview.md).
 *
 * CATATAN DESAIN: tak ada cara terverifikasi di codebase existing utk
 * auto-resolve issuer_cert_id dari pubkey key yang di-unlock — jadi
 * `--cert-id` WAJIB diisi manual operator, bukan ditebak.
 */
class LicenseIssueCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'license:issue
        {product : product_id}
        {node-pubkey? : node_pubkey device (kosongkan utk lisensi belum di-bind device)}
        {kind=lifetime : lifetime|subscription}
        {--role= : kosongkan supaya lokasi key diturunkan dari --cert-id}
        {--cert-id= : issuer_cert_id milik key ini (WAJIB, tak ada auto-resolve)}
        {--term-days= : wajib utk kind=subscription (effective_expiry = now + term-days)}
        {--order-ref-hash= : hash referensi order/pembayaran (opsional)}
        {--request-id= : idempotency key eksplisit, default hash argumen}';

    protected $description = 'Terbitkan IssuerEvent action=issue baru (tandatangani + siarkan lokal+p2p)';

    public function handle(LicenseIssuanceService $service): int
    {
        $certId = $this->option('cert-id');
        if ($certId === null || $certId === '') {
            $this->error('--cert-id wajib diisi (tak ada auto-resolve cert dari pubkey key yang di-unlock).');

            return self::FAILURE;
        }

        $kind = $this->argument('kind');
        if (! in_array($kind, [LicensePayload::KIND_LIFETIME, LicensePayload::KIND_SUBSCRIPTION], true)) {
            $this->error("kind tak dikenal: {$kind} (harus lifetime|subscription).");

            return self::FAILURE;
        }

        $termDays = $this->option('term-days');
        if ($kind === LicensePayload::KIND_SUBSCRIPTION && $termDays === null) {
            $this->error('--term-days wajib diisi utk kind=subscription.');

            return self::FAILURE;
        }

        $now = time();

        try {
            $key = $this->unlockSigningKey($this->option('role'), $certId, CertResolver::TYPE_OPERATIONAL_SIGNER, $now);
        } catch (RuntimeException) {
            return self::FAILURE;
        }

        $effectiveExpiry = $termDays !== null ? $now + ((int) $termDays * 86400) : null;
        $product = $this->argument('product');

        try {
            $result = $service->issue(
                issuerCertId: $certId,
                productId: $product,
                kind: $kind,
                nodePubkey: $this->argument('node-pubkey'),
                effectiveExpiry: $effectiveExpiry,
                termsHash: hash('sha256', $product.'|'.$kind),
                orderRefHash: $this->option('order-ref-hash'),
                authorizationRefs: [],
                key: $key,
                now: $now,
                requestId: $this->option('request-id'),
            );
        } catch (\Throwable $e) {
            $this->error("Gagal issue: {$e->getMessage()}");

            return self::FAILURE;
        }

        $event = $result['event'];
        $payload = $result['payload'];

        $this->info("IssuerEvent diterbitkan: event_id={$event->eventId} event_hash={$event->eventHash()}");

        if ($payload !== null) {
            $this->line('license_id: '.$payload->licenseId);
            $this->line('license_commitment: '.$payload->commitment());
            $this->warn('SIMPAN payload privat ini (tak ditampilkan ulang) — perlukan --payload-file utk license:renew/revoke/migrate & license:bundle:export berikutnya:');
            $this->line(json_encode($payload->toArray(), JSON_PRETTY_PRINT));
        } else {
            $this->comment('Request ini sudah pernah dipublish sebelumnya (idempoten) — payload privat tak dicetak ulang, cek license_bundle_vault/backup Anda.');
        }

        return self::SUCCESS;
    }
}
