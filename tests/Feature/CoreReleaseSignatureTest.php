<?php

namespace Tests\Feature;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Support\Release\CoreRelease;
use Tests\TestCase;

/** Guards the core release artifact signature: it must bind the right artifact BYTES and not be reusable for another object. */
class CoreReleaseSignatureTest extends TestCase
{
    /** A valid signature over this artifact stays valid after a JSON round trip. */
    public function test_signature_survives_serialization(): void
    {
        [$pub, $seed] = $this->kunci();

        $rilis = $this->rilis()->withSignature($this->rilis()->signWith($seed));

        $ulang = CoreRelease::fromArray(json_decode(json_encode($rilis->toArray()), true));

        $this->assertTrue($ulang->signatureValidFor($ulang->signature, $pub));
    }

    /** Changing one artifact byte voids its signature; a mirror swapping archive content cannot reuse the old one. */
    public function test_changed_artifact_hash_voids_signature(): void
    {
        [$pub, $seed] = $this->kunci();

        $tanda = $this->rilis()->signWith($seed);
        $palsu = $this->rilis(hash: str_repeat('f', 64));

        $this->assertFalse($palsu->signatureValidFor($tanda, $pub));
    }

    /** MANIFEST.json is signed too, not only the archive. */
    public function test_changed_manifest_voids_signature(): void
    {
        [$pub, $seed] = $this->kunci();

        $tanda = $this->rilis()->signWith($seed);
        $palsu = $this->rilis(manifest: str_repeat('e', 64));

        $this->assertFalse($palsu->signatureValidFor($tanda, $pub));
    }

    /** The core artifact `object_type` differs from package releases, so a core signature cannot be reread as a package release. */
    public function test_object_type_is_separate_from_package_release(): void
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
