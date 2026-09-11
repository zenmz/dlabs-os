<?php

namespace DLabs\DMarketLicensingKit\Console\Commands;

use App\Licensing\License\LicensePayload;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Console\Commands\Concerns\UnlocksKey;
use DLabs\DMarketLicensingKit\Issuance\LicenseIssuanceService;
use Illuminate\Console\Command;
use RuntimeException;

/**
 * `license:renew` — terbitkan IssuerEvent action=renew.
 *
 * CATATAN DESAIN (celah jujur): `LicensePayload` privat SAAT INI tak
 * tersimpan otomatis di mana pun yang bisa dilacak dari CLI (baru masuk
 * `license_bundle_vault` lewat `license:bundle:import` atau lewat
 * `license:issue` yang barusan Anda jalankan sendiri). Command ini SENGAJA
 * TIDAK berasumsi ada lookup otomatis yang belum tentu datanya ada — operator
 * WAJIB berikan file JSON `LicensePayload::toArray()` (output `license:issue`
 * sebelumnya, atau di-export manual dari `license_bundle_vault`) via
 * `--payload-file`.
 */
class LicenseRenewCommand extends Command
{
    use UnlocksKey;

    protected $signature = 'license:renew
        {--payload-file= : path JSON LicensePayload::toArray() current (WAJIB)}
        {--additional-term-days= : hari ditambahkan ke effective_expiry (WAJIB)}
        {--role= : kosongkan supaya lokasi key diturunkan dari --cert-id}
        {--cert-id= : cert_id pemegang key penandatangan (envelope-nya per-cert di vault)}
        {--request-id=}';

    protected $description = 'Terbitkan IssuerEvent action=renew utk lisensi subscription (--payload-file current)';

    public function handle(LicenseIssuanceService $service): int
    {
        $payloadFile = $this->option('payload-file');
        $termDays = $this->option('additional-term-days');

        if ($payloadFile === null || $termDays === null) {
            $this->error('--payload-file dan --additional-term-days wajib diisi.');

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
            $result = $service->renew($currentPayload, (int) $termDays * 86400, $key, $now, $this->option('request-id'));
        } catch (\Throwable $e) {
            $this->error("Gagal renew: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->printResult($result);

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

    private function printResult(array $result): void
    {
        $event = $result['event'];
        $payload = $result['payload'];

        $this->info("IssuerEvent diterbitkan: event_id={$event->eventId} event_hash={$event->eventHash()}");

        if ($payload !== null) {
            $this->line('license_commitment BARU: '.$payload->commitment());
            $this->warn('SIMPAN payload privat ini utk aksi berikutnya:');
            $this->line(json_encode($payload->toArray(), JSON_PRETTY_PRINT));
        } else {
            $this->comment('Request ini sudah pernah dipublish sebelumnya (idempoten).');
        }
    }
}
