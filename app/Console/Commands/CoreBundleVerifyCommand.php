<?php

namespace App\Console\Commands;

use App\Licensing\Store\CertResolver;
use App\Support\Release\CoreRelease;
use App\Support\Release\ReleaseArtifact;
use Illuminate\Console\Command;
use RuntimeException;

/** Proves provenance only on a machine that already holds a RootPolicy; a first install is only as strong as its delivery channel. */
class CoreBundleVerifyCommand extends Command
{
    protected $signature = 'core:bundle-verify
        {artefak : Artifact path (.tar.gz or .zip) to verify}';

    protected $description = 'Verify the signature of a core release artifact';

    public function handle(CertResolver $certs): int
    {
        try {
            $artefak = new ReleaseArtifact((string) $this->argument('artefak'));
            $manifestHash = $artefak->manifestHash();
        } catch (RuntimeException $e) {
            $this->error($e->getMessage());

            return self::FAILURE;
        }

        $sig = $artefak->pathTandaTangan();

        if (! is_file($sig)) {
            $this->error("Artifact is unsigned — {$sig} does not exist.");

            return self::FAILURE;
        }

        $data = json_decode((string) file_get_contents($sig), true);

        if (! is_array($data)) {
            $this->error("Signature file is not readable as JSON: {$sig}");

            return self::FAILURE;
        }

        $rilis = CoreRelease::fromArray($data);

        // Hashes before signature: a valid signature over a DIFFERENT artifact is the attack this guards against.
        foreach ([
            ['archive sha256', $artefak->hash(), $rilis->artifactHash],
            ['sha256 MANIFEST.json', $manifestHash, $rilis->manifestHash],
            ['archive size', (string) $artefak->ukuran(), (string) $rilis->artifactSize],
        ] as [$label, $nyata, $ditandatangani]) {
            if ($nyata !== $ditandatangani) {
                $this->error("{$label} does not match what was signed.");
                $this->line("  artifact     : {$nyata}");
                $this->line("  signature    : {$ditandatangani}");

                return self::FAILURE;
            }
        }

        $cert = $certs->resolveReleaseSigner($rilis->releaseSignerCertId);

        if ($cert === null) {
            $this->error("Release-signer cert {$rilis->releaseSignerCertId} is not in this machine's store — provenance cannot be proven here.");

            return self::FAILURE;
        }

        if (! $cert->allowsProduct(CoreBundleSignCommand::PRODUCT_ID)) {
            $this->error("Cert {$cert->certId} does not cover product ".CoreBundleSignCommand::PRODUCT_ID.'.');

            return self::FAILURE;
        }

        if (! $cert->isValidAt($rilis->issuedAt)) {
            $this->error("Cert {$cert->certId} was not valid when this artifact was signed.");

            return self::FAILURE;
        }

        if (! $rilis->signatureValidFor($rilis->signature, $cert->holderPubkey)) {
            $this->error('The signature is not valid for the cert it names.');

            return self::FAILURE;
        }

        $this->info('Signature valid.');
        $this->line('  release_id : '.$rilis->releaseId);
        $this->line('  version    : '.$rilis->version.' ('.$rilis->os.'-'.$rilis->arch.')');
        $this->line('  cert       : '.$cert->certId);

        return self::SUCCESS;
    }
}
