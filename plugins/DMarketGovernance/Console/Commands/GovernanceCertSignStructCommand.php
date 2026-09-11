<?php

namespace App\Plugins\DMarketGovernance\Console\Commands;

use App\Licensing\DomainSeparation;
use App\Licensing\Store\CertResolver;
use App\Licensing\Store\RootPolicyStore;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use DLabs\DMarketLicensingKit\KeyVault\RootShareEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\Support\KeyVaultPaths;
use Illuminate\Console\Command;

/**
 * Langkah 1 dari 2 utk menutup celah yang didokumentasikan di
 * `GovernanceCertIssueCommand` (payload.cert.root_signatures wajib SUDAH
 * ada, tapi belum ada alat utk membuatnya) — tandatangani STRUCT cert
 * (OperationalSignerCert/ResellerCert) itu sendiri, BEDA dari
 * `governance:root:sign-share` yang menandatangani AuthorityEvent
 * pembungkusnya. Stateless (signingBytes() murni dari field yang
 * disupply), jadi tak lewat IssuanceJournal seperti root ceremony
 * AuthorityEvent — dijalankan per holder, offline, root private key tak
 * pernah masuk server. Hasil {key_id,signature} dikumpulkan lalu diproses
 * `governance:cert:aggregate-struct`.
 */
class GovernanceCertSignStructCommand extends Command
{
    protected $signature = 'governance:cert:sign-struct
        {cert-type : operational-signer|reseller|release-signer}
        {holder : identitas root share, sama argumen key:root:generate-share}
        {--payload-file= : path JSON field cert TANPA root_signatures (WAJIB)}';

    protected $description = 'Buka root share holder & tandatangani struct cert (cert-issue baru) — langkah 1 sebelum aggregate-struct';

    private const array REQUIRED_FIELDS = [
        CertResolver::TYPE_OPERATIONAL_SIGNER => ['cert_id', 'holder_pubkey', 'capabilities', 'product_scope', 'quota', 'not_before', 'not_after'],
        CertResolver::TYPE_RESELLER => ['cert_id', 'reseller_pubkey', 'product_scope', 'allowed_kinds', 'max_subscription_days', 'base_quota', 'reseller_agreement_hash', 'not_before', 'not_after'],
        // Release signer tak punya capabilities/quota — capability-nya tunggal &
        // implisit (`package.release`, di-hardcode di payload cert).
        CertResolver::TYPE_RELEASE_SIGNER => ['cert_id', 'holder_pubkey', 'product_scope', 'not_before', 'not_after'],
    ];

    public function handle(RootPolicyStore $rootPolicyStore): int
    {
        $certType = $this->argument('cert-type');
        if (! isset(self::REQUIRED_FIELDS[$certType])) {
            $this->error('cert-type tak dikenal: '.$certType.' (harus salah satu dari: '.implode(', ', array_keys(self::REQUIRED_FIELDS)).').');

            return self::FAILURE;
        }

        $payloadFile = $this->option('payload-file');
        if ($payloadFile === null || $payloadFile === '') {
            $this->error('--payload-file wajib diisi (path JSON field cert TANPA root_signatures).');

            return self::FAILURE;
        }

        if (! is_file($payloadFile)) {
            $this->error("File tidak ditemukan: {$payloadFile}");

            return self::FAILURE;
        }

        $fields = json_decode(file_get_contents($payloadFile), true);
        if (! is_array($fields)) {
            $this->error("Isi {$payloadFile} bukan JSON object valid.");

            return self::FAILURE;
        }

        $missing = array_diff(self::REQUIRED_FIELDS[$certType], array_keys($fields));
        if ($missing !== []) {
            $this->error('Field wajib hilang di payload-file: '.implode(', ', $missing));

            return self::FAILURE;
        }

        $fields += [
            'network_id' => DomainSeparation::NETWORK_ID,
            'schema_version' => DomainSeparation::SCHEMA_VERSION,
            'root_epoch' => $rootPolicyStore->current()->epoch,
            'display_name_hash' => null,
        ];
        $fields['root_signatures'] = [];

        $struct = CertResolver::buildFromPayload($certType, $fields);
        if ($struct === null) {
            $this->error('Gagal membangun struct cert dari payload-file — periksa isi field.');

            return self::FAILURE;
        }

        $holder = $this->argument('holder');
        $path = KeyVaultPaths::rootShare($holder);
        $rootShare = new RootShareEnvelope(DomainSeparation::NETWORK_ID, $path, MachineIdResolver::detect());

        if (! $rootShare->exists()) {
            $this->error("Root share holder \"{$holder}\" tidak ditemukan di {$path} — jalankan key:root:generate-share dulu.");

            return self::FAILURE;
        }

        $passphrase = $this->secret("Passphrase root share holder \"{$holder}\"");

        try {
            $unlocked = $rootShare->open($passphrase, time());
        } catch (\Throwable $e) {
            $this->error("Gagal buka root share: {$e->getMessage()}");

            return self::FAILURE;
        }

        $signature = $unlocked->sign($struct->signingBytes());

        $this->info("Signature holder \"{$holder}\" atas struct cert \"{$fields['cert_id']}\" berhasil dibuat.");
        $this->comment('Kirim JSON di bawah ini ke penyelenggara ceremony (via file/QR/channel aman):');
        $this->line(json_encode(['key_id' => $holder, 'signature' => $signature], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));

        return self::SUCCESS;
    }
}
