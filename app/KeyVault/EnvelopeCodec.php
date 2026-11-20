<?php

namespace App\KeyVault;

use App\Licensing\Canonical;

/**
 * Argon2id wrapping-key derivation + XChaCha20-Poly1305 AEAD:
 *
 *   password_input = UTF8(passphrase) || 0x00 || UTF8(platform_namespace) || 0x00 || UTF8(machine_id)
 *   wrapping_key   = Argon2id(password_input, salt, params, 32 bytes)
 *   AAD            = canonical(format_version, key_role, network_id, public_key, kdf)
 *   ciphertext     = XChaCha20Poly1305(wrapping_key).encrypt(nonce, private_key, AAD)
 *
 * The private key is stored as a raw 32-byte ed25519 seed (not the 64-byte libsodium secretkey) to stay compatible with `iroh::SecretKey`.
 */
final class EnvelopeCodec
{
    public const int FORMAT_VERSION = 1;

    public static function seal(
        string $keyRole,
        string $networkId,
        string $privateKeySeedHex,
        string $passphrase,
        string $platformNamespace,
        string $machineId,
        ?KdfParams $kdf = null,
    ): KeyEnvelope {
        $publicKeyHex = Canonical::keypairFromSeed($privateKeySeedHex)['public_hex'];
        $kdf ??= KdfParams::generate();

        $wrappingKey = self::deriveWrappingKey($passphrase, $platformNamespace, $machineId, $kdf);
        $nonce = random_bytes(SODIUM_CRYPTO_AEAD_XCHACHA20POLY1305_IETF_NPUBBYTES);

        $envelopeForAad = new KeyEnvelope(
            self::FORMAT_VERSION, $keyRole, $networkId, $publicKeyHex, $kdf,
            new CipherEnvelope(bin2hex($nonce), ''),
        );
        $aad = Canonical::encode($envelopeForAad->aadPayload());

        $ciphertext = sodium_crypto_aead_xchacha20poly1305_ietf_encrypt(
            Canonical::hexDecode($privateKeySeedHex), $aad, $nonce, $wrappingKey,
        );
        sodium_memzero($wrappingKey);

        return new KeyEnvelope(
            self::FORMAT_VERSION, $keyRole, $networkId, $publicKeyHex, $kdf,
            new CipherEnvelope(bin2hex($nonce), bin2hex($ciphertext)),
        );
    }

    /** @return string raw 32-byte ed25519 seed (hex) */
    public static function open(
        KeyEnvelope $envelope,
        string $passphrase,
        string $platformNamespace,
        string $machineId,
    ): string {
        $wrappingKey = self::deriveWrappingKey($passphrase, $platformNamespace, $machineId, $envelope->kdf);
        $aad = Canonical::encode($envelope->aadPayload());
        $nonce = Canonical::hexDecode($envelope->cipher->nonceHex);
        $ciphertext = Canonical::hexDecode($envelope->cipher->ciphertextHex);

        $plaintext = sodium_crypto_aead_xchacha20poly1305_ietf_decrypt($ciphertext, $aad, $nonce, $wrappingKey);
        sodium_memzero($wrappingKey);

        if ($plaintext === false) {
            throw new EnvelopeDecryptionException('Failed to open envelope: wrong passphrase/machine-id or corrupt file.');
        }

        $seedHex = Canonical::hexEncode($plaintext);
        $derivedPublicHex = Canonical::keypairFromSeed($seedHex)['public_hex'];

        if (! hash_equals($envelope->publicKeyHex, $derivedPublicHex)) {
            throw new EnvelopeDecryptionException('Decrypted public key does not match the envelope: corrupt or tampered file.');
        }

        return $seedHex;
    }

    private static function deriveWrappingKey(string $passphrase, string $platformNamespace, string $machineId, KdfParams $kdf): string
    {
        $passwordInput = $passphrase."\0".$platformNamespace."\0".$machineId;
        $salt = Canonical::hexDecode($kdf->saltHex);

        return sodium_crypto_pwhash(
            32,
            $passwordInput,
            $salt,
            $kdf->iterations,
            $kdf->memoryKib * 1024,
            SODIUM_CRYPTO_PWHASH_ALG_ARGON2ID13,
        );
    }
}
