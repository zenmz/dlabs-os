<?php

namespace App\Wallet\KeyVault;

use App\Support\Canonical;
use DLabs\DMarketLicensingKit\KeyVault\KdfParams;
use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdAdapter;
use RuntimeException;
use SensitiveParameter;

/**
 * Argon2id → XChaCha20-Poly1305 untuk bundle kunci holder — formula yang sama
 * dengan `DLabs\DMarketLicensingKit\KeyVault\EnvelopeCodec` (45-key-protection.md),
 * dengan **satu perbedaan yang disengaja**: `machine_id` hanya ikut kalau
 * purpose-nya machine-bound.
 *
 *   password_input = passphrase ‖ 0x00 ‖ purpose [‖ 0x00 ‖ platform_ns ‖ 0x00 ‖ machine_id]
 *   wrapping_key   = Argon2id(password_input, salt, params, 32 byte)
 *   AAD            = canonical(format_version, purpose, account_id, master_pubkey, machine_bound, kdf)
 *   ciphertext     = XChaCha20Poly1305(wrapping_key).encrypt(nonce, secret_material, AAD)
 *
 * Kenapa `purpose` ikut ke derivasi, bukan cuma ke AAD: dengan begitu passphrase
 * yang sama menghasilkan wrapping key berbeda untuk envelope lokal dan recovery
 * package. Kalau cuma di AAD, keduanya berbagi kunci dan pemisahannya tinggal
 * label yang bisa diedit.
 */
final class BundleCodec
{
    public static function seal(
        WalletKeyBundle $bundle,
        #[SensitiveParameter] string $passphrase,
        BundlePurpose $purpose,
        ?MachineIdAdapter $machine = null,
        ?KdfParams $kdf = null,
    ): SealedBundle {
        $material = $purpose->carriesSpendKey() ? $bundle : $bundle->withoutSpendKey();
        $kdf ??= KdfParams::generate();
        $publicKeys = $bundle->publicKeys();

        $envelope = new SealedBundle(
            formatVersion: SealedBundle::FORMAT_VERSION,
            purpose: $purpose,
            accountId: $bundle->accountId,
            walletMasterPubkey: $publicKeys['wallet_master_pubkey'],
            machineBound: $purpose->machineBound(),
            kdf: $kdf,
            nonceHex: '',
            ciphertextHex: '',
        );

        $wrappingKey = self::deriveWrappingKey($passphrase, $purpose, $machine, $kdf);
        $nonce = random_bytes(SODIUM_CRYPTO_AEAD_XCHACHA20POLY1305_IETF_NPUBBYTES);

        $ciphertext = sodium_crypto_aead_xchacha20poly1305_ietf_encrypt(
            json_encode($material->secretMaterial()),
            Canonical::encode($envelope->aadFields()),
            $nonce,
            $wrappingKey,
        );

        sodium_memzero($wrappingKey);

        return new SealedBundle(
            formatVersion: SealedBundle::FORMAT_VERSION,
            purpose: $purpose,
            accountId: $bundle->accountId,
            walletMasterPubkey: $publicKeys['wallet_master_pubkey'],
            machineBound: $purpose->machineBound(),
            kdf: $kdf,
            nonceHex: bin2hex($nonce),
            ciphertextHex: bin2hex($ciphertext),
        );
    }

    public static function open(
        SealedBundle $envelope,
        #[SensitiveParameter] string $passphrase,
        ?MachineIdAdapter $machine = null,
    ): WalletKeyBundle {
        $wrappingKey = self::deriveWrappingKey($passphrase, $envelope->purpose, $machine, $envelope->kdf);

        $plaintext = sodium_crypto_aead_xchacha20poly1305_ietf_decrypt(
            hex2bin($envelope->ciphertextHex),
            Canonical::encode($envelope->aadFields()),
            hex2bin($envelope->nonceHex),
            $wrappingKey,
        );

        sodium_memzero($wrappingKey);

        if ($plaintext === false) {
            // Satu pesan untuk semua sebab (passphrase salah, mesin berbeda,
            // metadata diubah) — membedakannya memberi tahu penyerang bagian
            // mana yang sudah benar.
            throw new RuntimeException('Bundle kunci tidak dapat dibuka: passphrase salah, device berbeda, atau envelope rusak.');
        }

        return WalletKeyBundle::fromSecretMaterial(json_decode($plaintext, true));
    }

    private static function deriveWrappingKey(
        #[SensitiveParameter] string $passphrase,
        BundlePurpose $purpose,
        ?MachineIdAdapter $machine,
        KdfParams $kdf,
    ): string {
        $input = $passphrase."\0".$purpose->value;

        if ($purpose->machineBound()) {
            if ($machine === null) {
                throw new RuntimeException("Purpose `{$purpose->value}` machine-bound tapi tak diberi MachineIdAdapter.");
            }

            $input .= "\0".$machine->platformNamespace()."\0".$machine->current();
        }

        return sodium_crypto_pwhash(
            32,
            $input,
            hex2bin($kdf->saltHex),
            $kdf->iterations,
            $kdf->memoryKib * 1024,
            SODIUM_CRYPTO_PWHASH_ALG_ARGON2ID13,
        );
    }
}
