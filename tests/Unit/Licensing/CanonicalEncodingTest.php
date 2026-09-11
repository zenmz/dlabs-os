<?php

namespace Tests\Unit\Licensing;

use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Licensing\Concerns\GeneratesTestKeys;

/**
 * Gate G1 (docs/10-planning/50-dmarket/60-decision-register.md):
 * canonical bytes/hash stabil, domain-separation, schema/network rejection,
 * mutation test (1 bit berubah -> verify gagal).
 */
class CanonicalEncodingTest extends TestCase
{
    use GeneratesTestKeys;

    private function goldenVectors(): array
    {
        return json_decode(
            file_get_contents(dirname(__DIR__, 2).'/Fixtures/licensing/golden-vectors.json'),
            true,
        );
    }

    public function test_canonical_encoding_cocok_golden_vector(): void
    {
        foreach ($this->goldenVectors()['canonical_vectors'] as $case) {
            $canonical = Canonical::encode($case['payload']);
            $this->assertSame($case['canonical'], $canonical, 'canonical encoding drift terdeteksi');
            $this->assertSame($case['sha256_hex'], Canonical::sha256Hex($canonical));
        }
    }

    public function test_key_object_diurutkan_deterministik_tanpa_peduli_urutan_input(): void
    {
        $a = Canonical::encode(['z' => 1, 'a' => 2, 'm' => 3]);
        $b = Canonical::encode(['m' => 3, 'a' => 2, 'z' => 1]);

        $this->assertSame($a, $b);
        $this->assertSame('{"a":2,"m":3,"z":1}', $a);
    }

    public function test_list_array_mempertahankan_urutan_posisi(): void
    {
        $this->assertSame('[3,1,2]', Canonical::encode([3, 1, 2]));
    }

    public function test_field_null_ditulis_eksplisit_bukan_diomit(): void
    {
        $this->assertSame('{"a":null}', Canonical::encode(['a' => null]));
    }

    public function test_sign_verify_roundtrip_cocok_golden_vector(): void
    {
        $vector = $this->goldenVectors()['sign_vector'];

        $signingBytes = Canonical::signingBytes(DomainSeparation::TAG, $vector['object_type'], $vector['payload']);

        $this->assertSame($vector['signing_bytes_hex'], bin2hex($signingBytes));
        $this->assertSame($vector['signature_hex'], Canonical::sign($signingBytes, $vector['seed_hex']));
        $this->assertTrue(Canonical::verify($signingBytes, $vector['signature_hex'], $vector['public_key_hex']));
    }

    public function test_domain_separation_mencegah_replay_lintas_object_type(): void
    {
        $keypair = $this->keypair(1);
        $payload = ['cert_id' => 'x'];

        $bytesA = Canonical::signingBytes(DomainSeparation::TAG, 'object-a', $payload);
        $bytesB = Canonical::signingBytes(DomainSeparation::TAG, 'object-b', $payload);

        $signature = Canonical::sign($bytesA, $this->seed(1));

        $this->assertTrue(Canonical::verify($bytesA, $signature, $keypair['public_hex']));
        $this->assertFalse(Canonical::verify($bytesB, $signature, $keypair['public_hex']), 'signature object-a tidak boleh valid utk object-b (replay lintas object_type)');
    }

    public function test_domain_separation_mencegah_replay_lintas_network(): void
    {
        $keypair = $this->keypair(2);
        $payload = ['network_id' => 'dlabsos-production-v1'];

        $prodBytes = Canonical::signingBytes(DomainSeparation::TAG, 'x', ['network_id' => 'dlabsos-production-v1']);
        $stagingBytes = Canonical::signingBytes(DomainSeparation::TAG, 'x', ['network_id' => 'dlabsos-staging-v1']);

        $signature = Canonical::sign($prodBytes, $this->seed(2));

        $this->assertTrue(Canonical::verify($prodBytes, $signature, $keypair['public_hex']));
        $this->assertFalse(Canonical::verify($stagingBytes, $signature, $keypair['public_hex']));
    }

    public function test_mutation_satu_bit_pada_signature_membuat_verify_gagal(): void
    {
        $keypair = $this->keypair(3);
        $bytes = Canonical::signingBytes(DomainSeparation::TAG, 'mutation-test', ['a' => 1]);
        $signature = Canonical::sign($bytes, $this->seed(3));

        $raw = hex2bin($signature);
        $raw[0] = chr(ord($raw[0]) ^ 0b00000001);
        $tamperedSignature = bin2hex($raw);

        $this->assertNotSame($signature, $tamperedSignature);
        $this->assertFalse(Canonical::verify($bytes, $tamperedSignature, $keypair['public_hex']));
    }

    public function test_mutation_satu_bit_pada_payload_membuat_verify_gagal(): void
    {
        $keypair = $this->keypair(4);
        $bytesOriginal = Canonical::signingBytes(DomainSeparation::TAG, 'mutation-test', ['amount' => 100]);
        $signature = Canonical::sign($bytesOriginal, $this->seed(4));

        $bytesMutated = Canonical::signingBytes(DomainSeparation::TAG, 'mutation-test', ['amount' => 101]);

        $this->assertTrue(Canonical::verify($bytesOriginal, $signature, $keypair['public_hex']));
        $this->assertFalse(Canonical::verify($bytesMutated, $signature, $keypair['public_hex']));
    }

    public function test_hex_decode_menolak_string_bukan_hex(): void
    {
        $this->expectException(\InvalidArgumentException::class);
        Canonical::hexDecode('not-hex-zzz');
    }

    public function test_unsupported_value_type_ditolak(): void
    {
        $this->expectException(\InvalidArgumentException::class);
        Canonical::encode(['x' => 1.5]);
    }
}
