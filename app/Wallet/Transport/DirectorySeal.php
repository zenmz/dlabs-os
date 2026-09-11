<?php

namespace App\Wallet\Transport;

use App\Support\Canonical;
use SodiumException;

/**
 * Kerahasiaan payload TrustDirectory di atas feed.
 *
 * **Kenapa lapisan ini ada sama sekali.** `FeedEvent` kernel ditandatangani
 * tapi TIDAK dienkripsi, dan itu keputusan kernel yang disengaja (shared state
 * multi-reader). Isi directory justru sebaliknya: nama, kontak, relasi
 * introducer, dan siapa memiliki account mana. Invariant #8 menyatakan data
 * directory tidak perlu dipublikasikan di luar pool — jadi kerahasiaannya
 * adalah tanggung jawab plugin, dan membatasi nama topic bukan kerahasiaan
 * (topic tak pernah menahan siapa pun yang sudah jadi kontak).
 *
 * XChaCha20-Poly1305 dengan kunci pool per epoch. **AAD memuat `feed_id`,
 * `epoch`, dan `object_type`** — dan itu bukan hiasan: tanpanya, amplop yang
 * sah dari feed lain (atau amplop `membership` yang diaku sebagai `binding`)
 * tetap terbuka mulus dan ditelan pipeline sebagai objek yang salah. Dengan
 * AAD, memindahkan amplop mengubah maknanya menjadi "gagal buka", bukan
 * "terbaca sebagai sesuatu yang lain".
 */
final class DirectorySeal
{
    public static function generateKeyHex(): string
    {
        return bin2hex(random_bytes(SODIUM_CRYPTO_AEAD_XCHACHA20POLY1305_IETF_KEYBYTES));
    }

    /**
     * @param  array<string, mixed>  $payload
     * @return array{epoch: int, nonce: string, ciphertext: string}
     */
    public static function seal(array $payload, string $keyHex, string $feedId, int $epoch, string $objectType): array
    {
        $nonce = random_bytes(SODIUM_CRYPTO_AEAD_XCHACHA20POLY1305_IETF_NPUBBYTES);

        $ciphertext = sodium_crypto_aead_xchacha20poly1305_ietf_encrypt(
            Canonical::encode($payload),
            self::aad($feedId, $epoch, $objectType),
            $nonce,
            Canonical::hexDecode($keyHex),
        );

        return [
            'epoch' => $epoch,
            'nonce' => bin2hex($nonce),
            'ciphertext' => base64_encode($ciphertext),
        ];
    }

    /**
     * @param  array<string, mixed>  $sealed
     * @return array<string, mixed>
     *
     * @throws SealOpenFailed
     */
    public static function open(array $sealed, string $keyHex, string $feedId, string $objectType): array
    {
        $epoch = $sealed['epoch'] ?? null;
        $nonceHex = $sealed['nonce'] ?? null;
        $ciphertextB64 = $sealed['ciphertext'] ?? null;

        if (! is_int($epoch) || ! is_string($nonceHex) || ! is_string($ciphertextB64)) {
            throw SealOpenFailed::because(SealOpenFailed::REASON_MALFORMED, 'field epoch/nonce/ciphertext tak lengkap');
        }

        $ciphertext = base64_decode($ciphertextB64, true);
        if ($ciphertext === false) {
            throw SealOpenFailed::because(SealOpenFailed::REASON_MALFORMED, 'ciphertext bukan base64 yang sah');
        }

        try {
            $plaintext = sodium_crypto_aead_xchacha20poly1305_ietf_decrypt(
                $ciphertext,
                self::aad($feedId, $epoch, $objectType),
                Canonical::hexDecode($nonceHex),
                Canonical::hexDecode($keyHex),
            );
        } catch (SodiumException $e) {
            throw SealOpenFailed::because(SealOpenFailed::REASON_MALFORMED, $e->getMessage());
        }

        // `false` di sini berarti tag Poly1305 tidak cocok: kunci salah, AAD
        // berbeda (amplop dipindah), atau byte-nya diubah. Tidak dibedakan lebih
        // jauh DI SINI karena kriptografinya memang tak bisa membedakannya —
        // pemanggil yang tahu konteksnya (punya kunci epoch atau tidak) yang
        // menerjemahkannya jadi alasan yang lebih spesifik.
        if ($plaintext === false) {
            throw SealOpenFailed::because(SealOpenFailed::REASON_TAMPERED, "segel tidak cocok untuk feed {$feedId} objek {$objectType}");
        }

        $decoded = json_decode($plaintext, true);

        if (! is_array($decoded)) {
            throw SealOpenFailed::because(SealOpenFailed::REASON_MALFORMED, 'plaintext bukan JSON objek');
        }

        return $decoded;
    }

    private static function aad(string $feedId, int $epoch, string $objectType): string
    {
        return Canonical::encode([
            'epoch' => $epoch,
            'feed_id' => $feedId,
            'object_type' => $objectType,
        ]);
    }
}
