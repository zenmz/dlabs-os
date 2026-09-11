<?php

namespace Tests\Unit\Wallet;

use App\Support\Canonical;
use App\Wallet\DomainSeparation;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsSampleStructs;

/**
 * Tujuh belas struct signed DWallet dikunci ke vektor emas: canonical bytes, content hash,
 * dan signature. Kalau salah satu bergeser, test ini merah — dan itu memang
 * tujuannya, karena pergeseran diam-diam adalah satu-satunya cara kegagalan
 * kelas ini sampai ke produksi.
 */
class SignedStructVectorTest extends TestCase
{
    use BuildsSampleStructs;

    private function vectors(): array
    {
        return json_decode(
            file_get_contents(dirname(__DIR__, 2).'/Fixtures/wallet/golden-vectors.json'),
            true,
        )['struct_vectors'];
    }

    public function test_semua_struct_signed_punya_vektor(): void
    {
        $this->assertCount(17, $this->sampleStructs());
        $this->assertSame(array_keys($this->sampleStructs()), array_keys($this->vectors()));
    }

    public function test_canonical_dan_content_hash_cocok_vektor_emas(): void
    {
        $vectors = $this->vectors();

        foreach ($this->sampleStructs() as $name => $struct) {
            $this->assertSame($vectors[$name]['object_type'], $struct->objectType(), "object_type drift: {$name}");
            $this->assertSame($vectors[$name]['canonical'], Canonical::encode($struct->payload()), "canonical drift: {$name}");
            $this->assertSame($vectors[$name]['content_hash'], $struct->contentHash(), "content_hash drift: {$name}");
            $this->assertSame(
                $vectors[$name]['signing_bytes_sha256'],
                Canonical::sha256Hex($struct->signingBytes()),
                "signing bytes drift: {$name}"
            );
        }
    }

    public function test_signature_vektor_emas_masih_valid(): void
    {
        $vectors = $this->vectors();

        foreach ($this->sampleStructs() as $name => $struct) {
            $this->assertTrue(
                $struct->signatureValidFor($vectors[$name]['signature'], $vectors[$name]['signer_pubkey']),
                "signature vektor emas tidak lagi valid: {$name}"
            );
        }
    }

    public function test_payload_yang_dirusak_satu_karakter_membuat_signature_gagal(): void
    {
        $vectors = $this->vectors();

        foreach ($this->sampleStructs() as $name => $struct) {
            $payload = $struct->payload();
            $mutated = $this->mutateFirstScalar($payload);

            $bytes = Canonical::signingBytes(
                DomainSeparation::TAG,
                $struct->objectType(),
                $mutated,
            );

            $this->assertFalse(
                Canonical::verify($bytes, $vectors[$name]['signature'], $vectors[$name]['signer_pubkey']),
                "payload {$name} diubah tapi signature lama masih diterima"
            );
        }
    }

    public function test_payload_tidak_pernah_memuat_field_signature(): void
    {
        // Signature menandatangani payload; kalau ia ikut di dalamnya, objek
        // menandatangani dirinya sendiri dan verifikasinya jadi tak berarti.
        foreach ($this->sampleStructs() as $name => $struct) {
            $flat = json_encode($struct->payload());

            foreach (['"signature"', '_signature"', '_signatures"'] as $needle) {
                $this->assertStringNotContainsString($needle, $flat, "{$name} memuat field signature di payload");
            }
        }
    }

    public function test_schema_version_ikut_ditandatangani(): void
    {
        // Tanpa ini, downgrade schema tak terdeteksi: payload versi lama bisa
        // diklaim sebagai versi baru tanpa mengubah satu byte pun signature.
        foreach ($this->sampleStructs() as $name => $struct) {
            $this->assertArrayHasKey('schema_version', $struct->payload(), "{$name} tak membawa schema_version");
        }
    }

    /** @param  array<string, mixed>  $payload */
    private function mutateFirstScalar(array $payload): array
    {
        foreach ($payload as $key => $value) {
            if (is_int($value)) {
                $payload[$key] = $value + 1;

                return $payload;
            }

            if (is_string($value) && $value !== '') {
                $payload[$key] = $value.'x';

                return $payload;
            }
        }

        $payload['__mutasi'] = 1;

        return $payload;
    }
}
