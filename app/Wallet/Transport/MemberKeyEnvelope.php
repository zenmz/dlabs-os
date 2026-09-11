<?php

namespace App\Wallet\Transport;

use App\Support\Canonical;
use SodiumException;

/**
 * Amplop kunci epoch untuk satu member — `crypto_box_seal` (X25519 + ephemeral
 * key, anonim) ke kunci identitas member.
 *
 * **Kunci identitas dipakai ulang untuk enkripsi, dan itu disengaja.**
 * Ed25519 → X25519 adalah konversi baku yang libsodium sediakan justru untuk
 * ini; alternatifnya adalah kunci enkripsi kedua per member, yang berarti satu
 * lagi kunci untuk didaftarkan, dirotasi, dipulihkan, dan dilupakan orang.
 * Yang TIDAK boleh dipakai ulang adalah wallet spend key — itu kunci yang
 * memindahkan nilai, dan ia tidak pernah menyentuh lapisan ini.
 *
 * Anonim (`seal`, bukan `box`) karena penerima tak perlu membuktikan siapa
 * pengirim amplopnya: keotentikan epoch dijamin signature issuer atas
 * {@see DirectoryKeyEpoch}, yang membungkus seluruh daftar amplop sekaligus.
 */
final class MemberKeyEnvelope
{
    /** @return string amplop base64 untuk member ber-pubkey identitas Ed25519 tsb */
    public static function sealFor(string $epochKeyHex, string $memberIdentityPubkeyHex): string
    {
        $curvePub = sodium_crypto_sign_ed25519_pk_to_curve25519(Canonical::hexDecode($memberIdentityPubkeyHex));

        return base64_encode(sodium_crypto_box_seal(Canonical::hexDecode($epochKeyHex), $curvePub));
    }

    /**
     * @return string kunci epoch dalam hex
     *
     * @throws SealOpenFailed kalau amplop ini bukan untuk pemegang seed tsb
     */
    public static function open(string $sealedB64, string $memberIdentitySeedHex): string
    {
        $sealed = base64_decode($sealedB64, true);

        if ($sealed === false) {
            throw SealOpenFailed::because(SealOpenFailed::REASON_MALFORMED, 'amplop kunci bukan base64 yang sah');
        }

        $signKeypair = sodium_crypto_sign_seed_keypair(Canonical::hexDecode($memberIdentitySeedHex));

        $boxKeypair = sodium_crypto_box_keypair_from_secretkey_and_publickey(
            sodium_crypto_sign_ed25519_sk_to_curve25519(sodium_crypto_sign_secretkey($signKeypair)),
            sodium_crypto_sign_ed25519_pk_to_curve25519(sodium_crypto_sign_publickey($signKeypair)),
        );

        try {
            $key = sodium_crypto_box_seal_open($sealed, $boxKeypair);
        } catch (SodiumException $e) {
            throw SealOpenFailed::because(SealOpenFailed::REASON_MALFORMED, $e->getMessage());
        }

        // Amplop yang bukan untuk kita gagal di sini — dan inilah bentuk konkret
        // "bukan anggota pool": bukan ditolak gerbang, melainkan tak punya
        // amplop yang bisa dibuka. Outsider yang menerima seluruh event feed
        // tetap berhenti di baris ini.
        if ($key === false) {
            throw SealOpenFailed::because(SealOpenFailed::REASON_NOT_A_MEMBER, 'amplop kunci epoch bukan untuk kunci identitas ini');
        }

        return bin2hex($key);
    }
}
