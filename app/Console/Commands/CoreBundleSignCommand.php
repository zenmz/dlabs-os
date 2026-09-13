<?php

namespace App\Console\Commands;

use App\KeyVault\Console\UnlocksKey;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\CertResolver;
use App\Support\Release\CoreRelease;
use App\Support\Release\ReleaseArtifact;
use Illuminate\Console\Command;
use RuntimeException;
use Throwable;

/**
 * Tandatangani artefak rilis core dengan key release-signer.
 *
 * PERINTAH TERSENDIRI, BUKAN LANGKAH `core:bundle` — dan itu keputusan, bukan kemalasan.
 * Membuka key menuntut passphrase di depan orang; menyelipkannya ke perakitan berarti CI
 * harus memegang key penandatangan rilis, yaitu memindahkan seluruh nilai key itu ke
 * mesin yang paling mudah dikuasai orang lain. CI merakit tanpa tanda tangan; yang
 * menandatangani manusia, sesudahnya, di mesin yang memegang vault-nya.
 */
class CoreBundleSignCommand extends Command
{
    use UnlocksKey;

    /** Product id artefak core di `product_scope` cert release-signer. */
    public const string PRODUCT_ID = 'dlabsos-core';

    protected $signature = 'core:bundle-sign
        {artefak : Path artefak (.tar.gz atau .zip) yang akan ditandatangani}
        {--cert-id= : cert_id release-signer pemegang key}
        {--role= : Path envelope key kalau ia tak berada di lokasi baku}';

    protected $description = 'Tandatangani artefak rilis core dengan key release-signer';

    public function handle(CertResolver $certs): int
    {
        $certId = (string) $this->option('cert-id');

        if ($certId === '') {
            $this->error('--cert-id wajib: tanda tangan harus bisa ditelusuri ke cert release-signer tertentu.');

            return self::FAILURE;
        }

        try {
            $artefak = new ReleaseArtifact((string) $this->argument('artefak'));
            $manifest = $artefak->manifest();
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $cert = $certs->resolveReleaseSigner($certId);

        if ($cert === null) {
            $this->error("Cert release-signer {$certId} tak ada di store mesin ini.");

            return self::FAILURE;
        }

        if (! $cert->allowsProduct(self::PRODUCT_ID)) {
            $this->error("Cert {$certId} tak mencakup produk ".self::PRODUCT_ID.'.');

            return self::FAILURE;
        }

        $now = time();

        if (! $cert->isValidAt($now)) {
            $this->error("Cert {$certId} di luar masa berlakunya.");

            return self::FAILURE;
        }

        try {
            $key = $this->unlockSigningKey($this->option('role'), $certId, CertResolver::TYPE_RELEASE_SIGNER, $now);
        } catch (Throwable $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        // Key yang dibuka HARUS milik cert yang disebut. Tanpa baris ini sebuah tanda tangan
        // sah bisa terbit menunjuk cert yang tak pernah memegang key-nya, dan verifikasi di
        // tempat lain menolaknya tanpa petunjuk apa yang salah di sini.
        if ($key->publicKeyHex !== $cert->holderPubkey) {
            $this->error("Key yang dibuka bukan milik cert {$certId}.");

            return self::FAILURE;
        }

        $hash = $artefak->hash();

        $rilis = new CoreRelease(
            networkId: DomainSeparation::NETWORK_ID,
            releaseId: sprintf(
                'core:%s:%s-%s:%s',
                $manifest['versi'] ?? 'dev',
                $manifest['os'] ?? '?',
                $manifest['arch'] ?? '?',
                substr($hash, 0, 12),
            ),
            version: (string) ($manifest['versi'] ?? ''),
            os: (string) ($manifest['os'] ?? ''),
            arch: (string) ($manifest['arch'] ?? ''),
            commit: (string) ($manifest['commit'] ?? ''),
            artifactHash: $hash,
            artifactSize: $artefak->ukuran(),
            manifestHash: $artefak->manifestHash(),
            releaseSignerCertId: $certId,
            issuedAt: $now,
        );

        $rilis = $rilis->withSignature($rilis->signWith($key->seedHex()));

        file_put_contents(
            $artefak->pathTandaTangan(),
            json_encode($rilis->toArray(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE)."\n",
        );

        $this->info('Ditandatangani: '.$artefak->pathTandaTangan());
        $this->line('  release_id: '.$rilis->releaseId);
        $this->line('  sha256    : '.$hash);

        return self::SUCCESS;
    }
}
