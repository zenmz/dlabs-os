<?php

namespace Tests\Unit\KeyVault;

use App\KeyVault\CipherEnvelope;
use App\KeyVault\EnvelopeCodec;
use App\KeyVault\EnvelopeDecryptionException;
use App\KeyVault\KdfParams;
use App\KeyVault\KeyEnvelope;
use App\Licensing\Canonical;
use PHPUnit\Framework\TestCase;

/** Gate G5: plaintext key never appears; Argon2id wrong passphrase/machine-id/AAD gagal (mutation test). */
class EnvelopeCodecTest extends TestCase
{
    private function seal(?string $seedHex = null): array
    {
        $seedHex ??= bin2hex(random_bytes(32));
        $envelope = EnvelopeCodec::seal(
            keyRole: KeyEnvelope::ROLE_OPERATIONAL_ADMIN,
            networkId: 'dlabsos-production-v1',
            privateKeySeedHex: $seedHex,
            passphrase: 'correct horse battery staple long',
            platformNamespace: 'darwin',
            machineId: 'machine-abc-123',
        );

        return [$envelope, $seedHex];
    }

    public function test_seal_open_roundtrip_returns_same_seed(): void
    {
        [$envelope, $seedHex] = $this->seal();

        $opened = EnvelopeCodec::open($envelope, 'correct horse battery staple long', 'darwin', 'machine-abc-123');

        $this->assertSame($seedHex, $opened);
    }

    public function test_envelope_json_never_contains_plaintext_private_key(): void
    {
        [$envelope, $seedHex] = $this->seal();

        $json = $envelope->toJson();

        $this->assertStringNotContainsString($seedHex, $json);
        // Ciphertext MUST differ from the raw seed (proves real encryption, not a mere re-encode).
        $this->assertNotSame($seedHex, $envelope->cipher->ciphertextHex);
    }

    public function test_wrong_passphrase_fails_decrypt(): void
    {
        [$envelope] = $this->seal();

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($envelope, 'totally wrong passphrase here', 'darwin', 'machine-abc-123');
    }

    public function test_wrong_machine_id_fails_decrypt(): void
    {
        [$envelope] = $this->seal();

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($envelope, 'correct horse battery staple long', 'darwin', 'different-machine-id');
    }

    public function test_wrong_platform_namespace_fails_decrypt(): void
    {
        [$envelope] = $this->seal();

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($envelope, 'correct horse battery staple long', 'linux', 'machine-abc-123');
    }

    public function test_mutated_aad_key_role_fails_decrypt(): void
    {
        [$envelope] = $this->seal();

        $tampered = KeyEnvelope::fromArray([
            ...$envelope->toArray(),
            'key_role' => KeyEnvelope::ROLE_RESELLER,
        ]);

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($tampered, 'correct horse battery staple long', 'darwin', 'machine-abc-123');
    }

    public function test_one_bit_ciphertext_mutation_fails_decrypt(): void
    {
        [$envelope] = $this->seal();

        $raw = hex2bin($envelope->cipher->ciphertextHex);
        $raw[0] = chr(ord($raw[0]) ^ 0b00000001);

        $tampered = KeyEnvelope::fromArray([
            ...$envelope->toArray(),
            'cipher' => [
                'algorithm' => $envelope->cipher::ALGORITHM,
                'nonce' => $envelope->cipher->nonceHex,
                'ciphertext' => bin2hex($raw),
            ],
        ]);

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($tampered, 'correct horse battery staple long', 'darwin', 'machine-abc-123');
    }

    public function test_public_key_mismatch_after_decrypt_is_rejected(): void
    {
        [$envelope] = $this->seal();

        // The envelope claims a public_key DIFFERENT from what the seed produces; AAD includes public_key,
        // so this actually fails at AAD first (proving both guard each other consistently).
        $tampered = KeyEnvelope::fromArray([
            ...$envelope->toArray(),
            'public_key' => str_repeat('ab', 32),
        ]);

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($tampered, 'correct horse battery staple long', 'darwin', 'machine-abc-123');
    }

    public function test_derived_pubkey_safety_net_rejects_even_if_aead_decrypt_succeeds(): void
    {
        // White-box: if seal() had a bug and encrypted a seed NOT matching the claimed public_key, AEAD decrypt alone
        // could succeed (AAD/nonce/ciphertext consistent), but the "derived public key must match" net in EnvelopeCodec::open() must still reject.
        $wrongSeedHex = bin2hex(random_bytes(32));
        $claimedPublicKeyHex = Canonical::keypairFromSeed(bin2hex(random_bytes(32)))['public_hex'];

        $kdf = KdfParams::generate();
        $passphrase = 'correct horse battery staple long';
        $platformNamespace = 'darwin';
        $machineId = 'machine-abc-123';

        $wrappingKey = sodium_crypto_pwhash(
            32,
            $passphrase."\0".$platformNamespace."\0".$machineId,
            hex2bin($kdf->saltHex),
            $kdf->iterations,
            $kdf->memoryKib * 1024,
            SODIUM_CRYPTO_PWHASH_ALG_ARGON2ID13,
        );

        $nonce = random_bytes(SODIUM_CRYPTO_AEAD_XCHACHA20POLY1305_IETF_NPUBBYTES);
        $selfConsistentEnvelope = new KeyEnvelope(
            EnvelopeCodec::FORMAT_VERSION, KeyEnvelope::ROLE_OPERATIONAL_ADMIN, 'dlabsos-production-v1',
            $claimedPublicKeyHex, $kdf, new CipherEnvelope(bin2hex($nonce), ''),
        );
        $aad = Canonical::encode($selfConsistentEnvelope->aadPayload());

        $ciphertext = sodium_crypto_aead_xchacha20poly1305_ietf_encrypt(hex2bin($wrongSeedHex), $aad, $nonce, $wrappingKey);

        $forgedEnvelope = new KeyEnvelope(
            EnvelopeCodec::FORMAT_VERSION, KeyEnvelope::ROLE_OPERATIONAL_ADMIN, 'dlabsos-production-v1',
            $claimedPublicKeyHex, $kdf, new CipherEnvelope(bin2hex($nonce), bin2hex($ciphertext)),
        );

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($forgedEnvelope, $passphrase, $platformNamespace, $machineId);
    }

    public function test_default_kdf_params_match_gate_g5(): void
    {
        $kdf = KdfParams::generate();

        $this->assertSame(65536, $kdf->memoryKib);
        $this->assertSame(3, $kdf->iterations);
        $this->assertSame(1, $kdf->parallelism);
        $this->assertSame('argon2id', KdfParams::ALGORITHM);
    }
}
