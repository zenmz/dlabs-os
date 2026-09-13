<?php

namespace Tests\Feature;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Support\Release\CoreRelease;
use Tests\TestCase;

/**
 * Penjaga tanda tangan artefak rilis core. Yang diuji di sini bukan kriptografinya —
 * `Canonical` sudah punya penjaganya sendiri — melainkan bahwa tanda tangan ini mengikat
 * BYTE artefak yang benar, dan tak bisa dipakai ulang sebagai objek lain.
 */
class CoreReleaseSignatureTest extends TestCase
{
    /** Tanda tangan yang sah atas artefak ini harus tetap sah setelah bolak-balik JSON. */
    public function test_tanda_tangan_bertahan_lewat_serialisasi(): void
    {
        [$pub, $seed] = $this->kunci();

        $rilis = $this->rilis()->withSignature($this->rilis()->signWith($seed));

        $ulang = CoreRelease::fromArray(json_decode(json_encode($rilis->toArray()), true));

        $this->assertTrue($ulang->signatureValidFor($ulang->signature, $pub));
    }

    /**
     * Satu byte artefak yang berubah membatalkan tanda tangannya. Ini seluruh gunanya:
     * mirror yang menukar isi arsip tak boleh bisa memakai ulang tanda tangan lama.
     */
    public function test_hash_artefak_yang_berubah_membatalkan_tanda_tangan(): void
    {
        [$pub, $seed] = $this->kunci();

        $tanda = $this->rilis()->signWith($seed);
        $palsu = $this->rilis(hash: str_repeat('f', 64));

        $this->assertFalse($palsu->signatureValidFor($tanda, $pub));
    }

    /**
     * MANIFEST.json ikut ditandatangani, bukan cuma arsipnya. Tanpa ini isi manifest bisa
     * ditukar di dalam arsip yang di-repack tanpa satu pun pemeriksaan berteriak.
     */
    public function test_manifest_yang_berubah_membatalkan_tanda_tangan(): void
    {
        [$pub, $seed] = $this->kunci();

        $tanda = $this->rilis()->signWith($seed);
        $palsu = $this->rilis(manifest: str_repeat('e', 64));

        $this->assertFalse($palsu->signatureValidFor($tanda, $pub));
    }

    /**
     * `object_type` artefak core BERBEDA dari rilis paket. Keduanya ditandatangani
     * release-signer yang sama, jadi tanpa pemisahan ini sebuah tanda tangan artefak core
     * bisa dibaca ulang sebagai rilis paket di jalur DMarket.
     */
    public function test_object_type_terpisah_dari_rilis_paket(): void
    {
        $this->assertSame(DomainSeparation::OBJECT_CORE_RELEASE, $this->rilis()->objectType());
        $this->assertNotSame(DomainSeparation::OBJECT_PACKAGE_RELEASE, $this->rilis()->objectType());
    }

    /** @return array{0: string, 1: string} publicKeyHex, secretSeedHex */
    private function kunci(): array
    {
        $seed = str_repeat('7a', 32);

        return [Canonical::keypairFromSeed($seed)['public_hex'], $seed];
    }

    private function rilis(?string $hash = null, ?string $manifest = null): CoreRelease
    {
        return new CoreRelease(
            networkId: DomainSeparation::NETWORK_ID,
            releaseId: 'core:1.0.0:linux-amd64:abc123abc123',
            version: '1.0.0',
            os: 'linux',
            arch: 'amd64',
            commit: 'deadbeef',
            artifactHash: $hash ?? str_repeat('a', 64),
            artifactSize: 123456,
            manifestHash: $manifest ?? str_repeat('b', 64),
            releaseSignerCertId: 'cert-uji',
            issuedAt: 1_700_000_000,
        );
    }
}
