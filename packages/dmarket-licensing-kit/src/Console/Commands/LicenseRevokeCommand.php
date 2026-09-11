<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\License\LicensePayload;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\Issuance\LicenseIssuanceService;
use Illuminate\Console\Command;
use RuntimeException;

/**
 * `license:revoke` — terbitkan IssuerEvent action=revoke.
 *
 * CATATAN DESAIN: sama seperti `license:renew` — `--payload-file` WAJIB
 * (LicensePayload privat current), tak ada lookup otomatis dari license_id
 * saja karena payload privat tak selalu tersimpan lokal.
 */
class LicenseRevokeCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'license:revoke
        {--payload-file= : path JSON LicensePayload::toArray() current (WAJIB)}
        {--reason-code= : kode alasan revoke (WAJIB)}
        {--role= : kosongkan supaya lokasi key diturunkan dari --cert-id}
        {--cert-id= : cert_id pemegang key penandatangan (envelope-nya per-cert di vault)}
        {--request-id=}';

    protected $description = 'Terbitkan IssuerEvent action=revoke (--payload-file current + --reason-code)';

    public function handle(LicenseIssuanceService $service): int
    {
        $payloadFile = $this->option('payload-file');
        $reasonCode = $this->option('reason-code');

        if ($payloadFile === null || $reasonCode === null) {
            $this->error('--payload-file dan --reason-code wajib diisi.');

            return self::FAILURE;
        }

        $currentPayload = $this->loadPayload($payloadFile);
        if ($currentPayload === null) {
            return self::FAILURE;
        }

        $now = time();

        try {
            $key = $this->unlockSigningKey($this->option('role'), $this->option('cert-id'), CertResolver::TYPE_OPERATIONAL_SIGNER, $now);
        } catch (RuntimeException) {
            return self::FAILURE;
        }

        try {
            $result = $service->revoke($currentPayload, $reasonCode, $key, $now, $this->option('request-id'));
        } catch (\Throwable $e) {
            $this->error("Gagal revoke: {$e->getMessage()}");

            return self::FAILURE;
        }

        $event = $result['event'];
        $this->info("IssuerEvent revoke diterbitkan: event_id={$event->eventId} event_hash={$event->eventHash()}");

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
