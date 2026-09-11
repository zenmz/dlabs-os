<?php

namespace Tests\Unit\DMarketLicensingKit\KeyVault;

use App\Licensing\Canonical;
use DLabs\DMarketLicensingKit\KeyVault\CipherEnvelope;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeCodec;
use DLabs\DMarketLicensingKit\KeyVault\EnvelopeDecryptionException;
use DLabs\DMarketLicensingKit\KeyVault\KdfParams;
use DLabs\DMarketLicensingKit\KeyVault\KeyEnvelope;
use PHPUnit\Framework\TestCase;

/** Gate G5: key plaintext tak pernah muncul; Argon2id wrong passphrase/machine-id/AAD gagal (mutation test). */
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

    public function test_seal_open_roundtrip_mengembalikan_seed_yang_sama(): void
    {
        [$envelope, $seedHex] = $this->seal();

        $opened = EnvelopeCodec::open($envelope, 'correct horse battery staple long', 'darwin', 'machine-abc-123');

        $this->assertSame($seedHex, $opened);
    }

    public function test_envelope_json_tidak_pernah_memuat_private_key_plaintext(): void
    {
        [$envelope, $seedHex] = $this->seal();

        $json = $envelope->toJson();

        $this->assertStringNotContainsString($seedHex, $json);
        // Ciphertext WAJIB beda dari seed mentah (bukti benar-benar terenkripsi, bukan sekadar re-encode).
        $this->assertNotSame($seedHex, $envelope->cipher->ciphertextHex);
    }

    public function test_wrong_passphrase_gagal_decrypt(): void
    {
        [$envelope] = $this->seal();

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($envelope, 'totally wrong passphrase here', 'darwin', 'machine-abc-123');
    }

    public function test_wrong_machine_id_gagal_decrypt(): void
    {
        [$envelope] = $this->seal();

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($envelope, 'correct horse battery staple long', 'darwin', 'different-machine-id');
    }

    public function test_wrong_platform_namespace_gagal_decrypt(): void
    {
        [$envelope] = $this->seal();

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($envelope, 'correct horse battery staple long', 'linux', 'machine-abc-123');
    }

    public function test_mutasi_aad_key_role_gagal_decrypt(): void
    {
        [$envelope] = $this->seal();

        $tampered = KeyEnvelope::fromArray([
            ...$envelope->toArray(),
            'key_role' => KeyEnvelope::ROLE_RESELLER,
        ]);

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($tampered, 'correct horse battery staple long', 'darwin', 'machine-abc-123');
    }

    public function test_mutasi_satu_bit_ciphertext_gagal_decrypt(): void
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

    public function test_public_key_mismatch_setelah_decrypt_ditolak(): void
    {
        [$envelope] = $this->seal();

        // Envelope diklaim public_key BEDA dari yang benar-benar dihasilkan seed —
        // ciphertext tetap decrypt sukses (AAD juga ikut berubah karena public_key
        // bagian AAD, jadi ini sebenarnya akan gagal di AAD dulu — buktikan dua-duanya
        // konsisten saling menjaga).
        $tampered = KeyEnvelope::fromArray([
            ...$envelope->toArray(),
            'public_key' => str_repeat('ab', 32),
        ]);

        $this->expectException(EnvelopeDecryptionException::class);
        EnvelopeCodec::open($tampered, 'correct horse battery staple long', 'darwin', 'machine-abc-123');
    }

    public function test_derived_pubkey_safety_net_menolak_meski_aead_decrypt_sukses(): void
    {
        // Skenario white-box: seandainya seal() punya bug dan mengenkripsi seed yang
        // TIDAK cocok dgn public_key yang diklaim envelope — AEAD decrypt sendiri BISA
        // sukses (AAD/nonce/ciphertext semua konsisten satu sama lain), tapi safety net
        // "derived public key wajib cocok" di EnvelopeCodec::open() harus tetap menolak.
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

    public function test_kdf_params_default_sesuai_gate_g5(): void
    {
        $kdf = KdfParams::generate();

        $this->assertSame(65536, $kdf->memoryKib);
        $this->assertSame(3, $kdf->iterations);
        $this->assertSame(1, $kdf->parallelism);
        $this->assertSame('argon2id', KdfParams::ALGORITHM);
    }
}
