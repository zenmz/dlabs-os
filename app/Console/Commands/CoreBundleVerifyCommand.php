<?php

namespace App\Console\Commands;

use App\Licensing\Store\CertResolver;
use App\Support\Release\CoreRelease;
use App\Support\Release\ReleaseArtifact;
use Illuminate\Console\Command;
use RuntimeException;

/**
 * Periksa tanda tangan artefak rilis core terhadap cert release-signer di store mesin ini.
 *
 * BATAS YANG DISEBUT APA ADANYA: yang dibuktikan di sini ASAL-USUL, dan pembuktiannya
 * menuntut mesin yang sudah memegang RootPolicy — `CertResolver` hanya melihat cert yang
 * sudah lolos ingest. Pemasangan PERTAMA di mesin kosong karena itu tetap sekuat kanal yang
 * mengantarkan artefaknya; yang dilakukan `install.sh` di sana cuma memeriksa keutuhan.
 */
class CoreBundleVerifyCommand extends Command
{
    protected $signature = 'core:bundle-verify
        {artefak : Path artefak (.tar.gz atau .zip) yang akan diperiksa}';

    protected $description = 'Verifikasi tanda tangan artefak rilis core';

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
            $this->error("Artefak tak bertanda tangan — {$sig} tak ada.");

            return self::FAILURE;
        }

        $data = json_decode((string) file_get_contents($sig), true);

        if (! is_array($data)) {
            $this->error("Berkas tanda tangan tak terbaca sebagai JSON: {$sig}");

            return self::FAILURE;
        }

        $rilis = CoreRelease::fromArray($data);

        // Hash diperiksa SEBELUM tanda tangan, dan urutannya bukan selera: tanda tangan yang
        // sah atas artefak LAIN adalah persis serangan yang tanda tangan ini ada untuk
        // menutup, dan pesannya harus menyebut byte-nya, bukan kriptografinya.
        foreach ([
            ['sha256 arsip', $artefak->hash(), $rilis->artifactHash],
            ['sha256 MANIFEST.json', $manifestHash, $rilis->manifestHash],
            ['ukuran arsip', (string) $artefak->ukuran(), (string) $rilis->artifactSize],
        ] as [$label, $nyata, $ditandatangani]) {
            if ($nyata !== $ditandatangani) {
                $this->error("{$label} tak cocok dengan yang ditandatangani.");
                $this->line("  artefak      : {$nyata}");
                $this->line("  tanda tangan : {$ditandatangani}");

                return self::FAILURE;
            }
        }

        $cert = $certs->resolveReleaseSigner($rilis->releaseSignerCertId);

        if ($cert === null) {
            $this->error("Cert release-signer {$rilis->releaseSignerCertId} tak ada di store mesin ini — asal-usulnya tak bisa dibuktikan di sini.");

            return self::FAILURE;
        }

        if (! $cert->allowsProduct(CoreBundleSignCommand::PRODUCT_ID)) {
            $this->error("Cert {$cert->certId} tak mencakup produk ".CoreBundleSignCommand::PRODUCT_ID.'.');

            return self::FAILURE;
        }

        if (! $cert->isValidAt($rilis->issuedAt)) {
            $this->error("Cert {$cert->certId} tak berlaku pada saat artefak ini ditandatangani.");

            return self::FAILURE;
        }

        if (! $rilis->signatureValidFor($rilis->signature, $cert->holderPubkey)) {
            $this->error('Tanda tangan tidak sah untuk cert yang disebutnya.');

            return self::FAILURE;
        }

        $this->info('Tanda tangan sah.');
        $this->line('  release_id : '.$rilis->releaseId);
        $this->line('  versi      : '.$rilis->version.' ('.$rilis->os.'-'.$rilis->arch.')');
        $this->line('  cert       : '.$cert->certId);

        return self::SUCCESS;
    }
}
