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

/** Separate from core:bundle on purpose: signing needs a human-held passphrase, so CI never holds the key. */
class CoreBundleSignCommand extends Command
{
    use UnlocksKey;

    /** Core artifact product id in the release-signer cert `product_scope`. */
    public const string PRODUCT_ID = 'dlabsos-core';

    protected $signature = 'core:bundle-sign
        {artefak : Artifact path (.tar.gz or .zip) to sign}
        {--cert-id= : release-signer cert_id holding the key}
        {--role= : Key envelope path if it is not at the standard location}';

    protected $description = 'Sign a core release artifact with the release-signer key';

    public function handle(CertResolver $certs): int
    {
        $certId = (string) $this->option('cert-id');

        if ($certId === '') {
            $this->error('--cert-id is required: the signature must be traceable to a specific release-signer cert.');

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
            $this->error("Release-signer cert {$certId} is not in this machine's store.");

            return self::FAILURE;
        }

        if (! $cert->allowsProduct(self::PRODUCT_ID)) {
            $this->error("Cert {$certId} does not cover product ".self::PRODUCT_ID.'.');

            return self::FAILURE;
        }

        $now = time();

        if (! $cert->isValidAt($now)) {
            $this->error("Cert {$certId} is outside its validity period.");

            return self::FAILURE;
        }

        try {
            $key = $this->unlockSigningKey($this->option('role'), $certId, CertResolver::TYPE_RELEASE_SIGNER, $now);
        } catch (Throwable $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        // Otherwise a valid signature could name a cert that never held the key.
        if ($key->publicKeyHex !== $cert->holderPubkey) {
            $this->error("The unlocked key does not belong to cert {$certId}.");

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

        $this->info('Signed: '.$artefak->pathTandaTangan());
        $this->line('  release_id: '.$rilis->releaseId);
        $this->line('  sha256    : '.$hash);

        return self::SUCCESS;
    }
}
