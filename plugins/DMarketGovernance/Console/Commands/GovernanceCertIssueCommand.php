<?php

namespace App\Plugins\DMarketGovernance\Console\Commands;

use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\CertResolver;
use DLabs\DMarketLicensingKit\Issuance\RootCeremonyDraft;
use Illuminate\Console\Command;
use Illuminate\Support\Str;

/**
 * `governance:cert-issue` — wrapper tipis di atas `RootCeremonyDraft::draft()`
 * utk action=cert-issue (penerbitan ResellerCert/OperationalSignerCert BARU
 * adalah governance event root-authored, sama seperti cascade mode=all).
 * TIDAK publish sendiri — masih perlu `governance:root:sign-share` (tiap
 * root holder) lalu `governance:root:aggregate-publish`.
 *
 * CATATAN DESAIN (celah info, lihat laporan sesi): `--payload-file` wajib
 * berisi `{"cert_type": "reseller"|"operational-signer", "cert": {...semua
 * field payload() cert ybs, DITAMBAH "root_signatures": [...]}}` — field
 * `cert.root_signatures` adalah signature root ATAS cert struct itu
 * sendiri (beda dari root_signatures AuthorityEvent pembungkus yang baru
 * didapat lewat sign-share/aggregate-publish SETELAH command ini). Command
 * ini TIDAK menyediakan mekanisme utk menandatangani cert struct itu
 * sendiri — operator wajib menyiapkannya lebih dulu (di luar scope Fase 3
 * sesi ini, lihat `App\Licensing\Store\CertResolver::resolve()` utk format
 * persis yang dibaca balik).
 */
class GovernanceCertIssueCommand extends Command
{
    protected $signature = 'governance:cert-issue
        {cert-type : reseller|operational-signer|release-signer}
        {--payload-file= : path JSON {cert_type, cert:{...}} (WAJIB)}
        {--request-id= : idempotency key eksplisit, default UUID acak}';

    protected $description = 'Draft AuthorityEvent action=cert-issue root-authored (langkah 1 root ceremony penerbitan cert baru)';

    private const array ALLOWED_TYPES = [
        CertResolver::TYPE_RESELLER,
        CertResolver::TYPE_OPERATIONAL_SIGNER,
        CertResolver::TYPE_RELEASE_SIGNER,
    ];

    public function handle(RootCeremonyDraft $draft): int
    {
        $certType = $this->argument('cert-type');
        if (! in_array($certType, self::ALLOWED_TYPES, true)) {
            $this->error('cert-type tak dikenal: '.$certType.' (harus salah satu dari: '.implode(', ', self::ALLOWED_TYPES).').');

            return self::FAILURE;
        }

        $payloadFile = $this->option('payload-file');
        if ($payloadFile === null || $payloadFile === '') {
            $this->error('--payload-file wajib diisi (path JSON {cert_type, cert:{...}}).');

            return self::FAILURE;
        }

        if (! is_file($payloadFile)) {
            $this->error("File tidak ditemukan: {$payloadFile}");

            return self::FAILURE;
        }

        $payload = json_decode(file_get_contents($payloadFile), true);
        if (! is_array($payload) || ! isset($payload['cert_type'], $payload['cert']) || ! is_array($payload['cert'])) {
            $this->error("Format {$payloadFile} tak valid — wajib ada cert_type & cert (object).");

            return self::FAILURE;
        }

        if ($payload['cert_type'] !== $certType) {
            $this->error("cert_type di dalam payload-file ({$payload['cert_type']}) tak sama dgn argumen cert-type ({$certType}).");

            return self::FAILURE;
        }

        if (! isset($payload['cert']['root_signatures']) || ! is_array($payload['cert']['root_signatures'])) {
            $this->error('payload-file.cert.root_signatures wajib ada — cert struct wajib sudah ditandatangani root sebelum dibungkus jadi governance event (lihat catatan desain di sumber command ini).');

            return self::FAILURE;
        }

        $requestId = $this->option('request-id') ?: (string) Str::uuid();

        try {
            $entry = $draft->draft(AuthorityEvent::ACTION_CERT_ISSUE, $payload, $requestId);
        } catch (\Throwable $e) {
            $this->error("Gagal draft: {$e->getMessage()}");

            return self::FAILURE;
        }

        $this->info("AuthorityEvent cert-issue draft tersimpan (status: {$entry->status}).");
        $this->line('request_id: '.$entry->request_id);
        $this->line('event_hash: '.$entry->event_hash);
        $this->newLine();
        $this->comment('Langkah selanjutnya (sama seperti governance:root:draft action lain):');
        $this->comment("  php artisan governance:root:sign-share {$entry->request_id} {holder}   (tiap root holder)");
        $this->comment('  php artisan governance:root:aggregate-publish '.$entry->request_id.' {signatures-file}');

        return self::SUCCESS;
    }
}
