<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\License\LicensePayload;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\Issuance\LicenseIssuanceService;
use Illuminate\Console\Command;
use RuntimeException;

/**
 * `license:migrate` — terbitkan IssuerEvent action=migrate (pindah node_pubkey).
 *
 * CATATAN DESAIN: `--payload-file` WAJIB (sama alasan renew/revoke).
 * `--requester-cert-id` dipisah dari `--cert-id` key ceremony (biasanya
 * sama dgn `issuer_cert_id` di tip, tapi MigrationGuard eksplisit membanding
 * requester vs issuer ASLI license — lihat MigrationGuard::assertAllowed()).
 */
class LicenseMigrateCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'license:migrate
        {new-node-pubkey : node_pubkey device baru}
        {--payload-file= : path JSON LicensePayload::toArray() current (WAJIB)}
        {--reason-code= : kode alasan migrate (WAJIB)}
        {--requester-cert-id= : cert_id yang meminta migrate (WAJIB, dicek MigrationGuard vs issuer asli)}
        {--role= : kosongkan supaya lokasi key diturunkan dari --cert-id}
        {--cert-id= : cert_id pemegang key penandatangan (envelope-nya per-cert di vault)}
        {--request-id=}';

    protected $description = 'Terbitkan IssuerEvent action=migrate (--payload-file current, --reason-code, --requester-cert-id)';

    public function handle(LicenseIssuanceService $service): int
    {
        $payloadFile = $this->option('payload-file');
        $reasonCode = $this->option('reason-code');
        $requesterCertId = $this->option('requester-cert-id');

        if ($payloadFile === null || $reasonCode === null || $requesterCertId === null) {
            $this->error('--payload-file, --reason-code, dan --requester-cert-id wajib diisi.');

            return self::FAILURE;
        }

        $currentPayload = $this->loadPayload($payloadFile);
        if ($currentPayload === null) {
            return self::FAILURE;
        }

        $now = time();

        try {
            $key = $this->unlockSigningKey($this->option('role'), ($this->option('cert-id') ?: $this->option('requester-cert-id')), CertResolver::TYPE_OPERATIONAL_SIGNER, $now);
        } catch (RuntimeException) {
            return self::FAILURE;
        }

        try {
            $result = $service->migrate(
                $currentPayload,
                $this->argument('new-node-pubkey'),
                $reasonCode,
                $requesterCertId,
                $key,
                $now,
                $this->option('request-id'),
            );
        } catch (\Throwable $e) {
            $this->error("Gagal migrate: {$e->getMessage()}");

            return self::FAILURE;
        }

        $event = $result['event'];
        $this->info("IssuerEvent migrate diterbitkan: event_id={$event->eventId} event_hash={$event->eventHash()}");

        if ($result['payload'] !== null) {
            $this->line(json_encode($result['payload']->toArray(), JSON_PRETTY_PRINT));
        } else {
            $this->comment('Request ini sudah pernah dipublish sebelumnya (idempoten).');
        }

        return self::SUCCESS;
    }

    private function loadPayload(string $path): ?LicensePayload
    {
        if (! is_file($path)) {
            $this->error("File payload tidak ditemukan: {$path}");

            return null;
        }

        $data = json_decode((string) file_get_contents($path), true);
        if (! is_array($data)) {
            $this->error("File payload bukan JSON valid: {$path}");

            return null;
        }

        return LicensePayload::fromArray($data);
    }
}
