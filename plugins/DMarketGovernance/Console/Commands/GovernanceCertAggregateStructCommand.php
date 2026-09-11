<?php

namespace App\Plugins\DMarketGovernance\Console\Commands;

use App\Licensing\DomainSeparation;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\RootPolicyStore;
use DLabs\DMarketLicensingKit\KeyVault\RootCeremonyAggregator;
use Illuminate\Console\Command;

/**
 * Langkah 2 dari 2 (setelah `governance:cert:sign-struct` dijalankan tiap
 * holder) — gabungkan signature struct cert terkumpul, verifikasi threshold
 * RootPolicy aktif tercapai, lalu susun payload `{cert_type, cert:{...,
 * root_signatures:[...]}}` siap dipakai `governance:cert-issue
 * --payload-file=` (command yang sudah ada, sebelumnya tak bisa benar-benar
 * dipakai krn field ini belum pernah bisa diisi).
 */
class GovernanceCertAggregateStructCommand extends Command
{
    protected $signature = 'governance:cert:aggregate-struct
        {cert-type : operational-signer|reseller|release-signer}
        {--payload-file= : path JSON field cert TANPA root_signatures, sama file dipakai sign-struct (WAJIB)}
        {--signatures-file= : path JSON array [{key_id,signature}, ...] terkumpul dari tiap holder (WAJIB)}
        {--out= : path tulis payload cert-issue hasil gabungan (default: cetak ke stdout)}';

    protected $description = 'Gabungkan signature struct cert terkumpul jadi payload siap governance:cert-issue';

    public function handle(RootPolicyStore $rootPolicyStore): int
    {
        $certType = $this->argument('cert-type');
        $allowedTypes = [CertResolver::TYPE_OPERATIONAL_SIGNER, CertResolver::TYPE_RESELLER, CertResolver::TYPE_RELEASE_SIGNER];
        if (! in_array($certType, $allowedTypes, true)) {
            $this->error('cert-type tak dikenal: '.$certType.' (harus salah satu dari: '.implode(', ', $allowedTypes).').');

            return self::FAILURE;
        }

        $payloadFile = $this->option('payload-file');
        $signaturesFile = $this->option('signatures-file');
        if ($payloadFile === null || $payloadFile === '' || $signaturesFile === null || $signaturesFile === '') {
            $this->error('--payload-file dan --signatures-file wajib diisi.');

            return self::FAILURE;
        }

        if (! is_file($payloadFile)) {
            $this->error("File tidak ditemukan: {$payloadFile}");

            return self::FAILURE;
        }

        if (! is_file($signaturesFile)) {
            $this->error("File tidak ditemukan: {$signaturesFile}");

            return self::FAILURE;
        }

        $fields = json_decode(file_get_contents($payloadFile), true);
        if (! is_array($fields)) {
            $this->error("Isi {$payloadFile} bukan JSON object valid.");

            return self::FAILURE;
        }

        $signatures = json_decode(file_get_contents($signaturesFile), true);
        if (! is_array($signatures)) {
            $this->error("Isi {$signaturesFile} bukan JSON array valid.");

            return self::FAILURE;
        }

        $policy = $rootPolicyStore->current();

        $fields += [
            'network_id' => DomainSeparation::NETWORK_ID,
            'schema_version' => DomainSeparation::SCHEMA_VERSION,
            'root_epoch' => $policy->epoch,
            'display_name_hash' => null,
        ];
        $fields['root_signatures'] = [];

        $struct = CertResolver::buildFromPayload($certType, $fields);
        if ($struct === null) {
            $this->error('Gagal membangun struct cert dari payload-file — periksa isi field.');

            return self::FAILURE;
        }

        $aggregated = RootCeremonyAggregator::aggregate($signatures, $policy->rootKeys, $struct->signingBytes());

        if (count($aggregated) < $policy->threshold) {
            $this->error('Signature valid & unik baru '.count($aggregated)." — belum cukup threshold {$policy->threshold}. Kumpulkan lagi via governance:cert:sign-struct.");

            return self::FAILURE;
        }

        $result = [
            'cert_type' => $certType,
            'cert' => [...$struct->payload(), 'root_signatures' => $aggregated],
        ];

        $json = json_encode($result, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES);

        $outPath = $this->option('out');
        if ($outPath !== null && $outPath !== '') {
            file_put_contents($outPath, $json.PHP_EOL);
            $this->info("Payload cert-issue ditulis ke {$outPath}.");
        } else {
            $this->line($json);
        }

        $this->newLine();
        $this->comment('Langkah selanjutnya:');
        $this->comment('  php artisan governance:cert-issue '.$certType.' --payload-file='.($outPath ?: '{path-file-di-atas}'));

        return self::SUCCESS;
    }
}
