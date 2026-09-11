<?php

namespace App\Support;

use InvalidArgumentException;

/**
 * Canonical encoding + hashing + ed25519 sign/verify — primitif DOMAIN-NETRAL,
 * dipakai lebih dari satu subsistem (licensing/DMarket lewat
 * `App\Licensing\Canonical`, ledger logam lewat `App\Wallet\SignedStruct`).
 *
 * Ada di `App\Support` justru supaya cuma ada SATU implementasi: byte yang
 * ditandatangani wajib identik di setiap tempat dan selamanya — pergeseran
 * sekecil apa pun (urutan key, null yang di-omit) membuat signature lama tak
 * dapat diverifikasi, dan gejalanya baru muncul jauh belakangan di node lain.
 *
 * Yang TIDAK boleh ikut netral: tag domain & kosakata `object_type`. Tiap
 * subsistem wajib punya `DomainSeparation` sendiri — itulah yang mencegah
 * signature satu network dipakai ulang di network lain.
 *
 * Kunci ed25519 dipakai dalam format hex 32-byte SEED (kompatibel dgn
 * iroh::SecretKey), bukan 64-byte libsodium secret key — supaya identity
 * node P2P bisa langsung dipakai sebagai pubkey penandatangan tanpa key
 * terpisah.
 */
class Canonical
{
    /**
     * Serialisasi deterministik: object key diurutkan (SORT_STRING), array
     * list tetap urut posisi, null ditulis eksplisit sebagai literal `null`
     * (BUKAN di-omit — supaya "field absen" vs "field null" tak pernah
     * ambigu saat verifikasi ulang).
     */
    public static function encode(array $data): string
    {
        return self::encodeValue($data);
    }

    public static function sha256Hex(string $bytes): string
    {
        return hash('sha256', $bytes);
    }

    /**
     * Byte yang ditandatangani untuk object bertipe $objectType dengan
     * payload (array assoc, TANPA field `signature`/`signatures`):
     * TAG || object_type || "\0" || sha256hex(canonical(payload)).
     */
    public static function signingBytes(string $tag, string $objectType, array $payload): string
    {
        $contentHash = self::sha256Hex(self::encode($payload));

        return $tag.$objectType."\0".$contentHash;
    }

    public static function sign(string $bytes, string $secretSeedHex): string
    {
        $keypair = self::keypairFromSeed($secretSeedHex);

        return self::hexEncode(sodium_crypto_sign_detached($bytes, $keypair['secret']));
    }

    public static function verify(string $bytes, string $signatureHex, string $publicKeyHex): bool
    {
        try {
            $signature = self::hexDecode($signatureHex);
            $publicKey = self::hexDecode($publicKeyHex);
        } catch (InvalidArgumentException) {
            return false;
        }

        if (strlen($signature) !== SODIUM_CRYPTO_SIGN_BYTES || strlen($publicKey) !== SODIUM_CRYPTO_SIGN_PUBLICKEYBYTES) {
            return false;
        }

        return sodium_crypto_sign_verify_detached($signature, $bytes, $publicKey);
    }

    /**
     * Derivasi keypair ed25519 raw (binary) dari 32-byte seed hex —
     * dipakai internal oleh sign() dan oleh test/fixture generator.
     *
     * @return array{public: string, secret: string, public_hex: string}
     */
    public static function keypairFromSeed(string $secretSeedHex): array
    {
        $seed = self::hexDecode($secretSeedHex);

        if (strlen($seed) !== SODIUM_CRYPTO_SIGN_SEEDBYTES) {
            throw new InvalidArgumentException('Seed ed25519 harus 32 byte (64 hex char).');
        }

        $keypair = sodium_crypto_sign_seed_keypair($seed);

        return [
            'public' => sodium_crypto_sign_publickey($keypair),
            'secret' => sodium_crypto_sign_secretkey($keypair),
            'public_hex' => self::hexEncode(sodium_crypto_sign_publickey($keypair)),
        ];
    }

    public static function hexEncode(string $bytes): string
    {
        return bin2hex($bytes);
    }

    public static function hexDecode(string $hex): string
    {
        if ($hex === '' || ! ctype_xdigit($hex) || strlen($hex) % 2 !== 0) {
            throw new InvalidArgumentException("Bukan hex string valid: {$hex}");
        }

        return hex2bin($hex);
    }

    private static function encodeValue(mixed $value): string
    {
        if (is_array($value)) {
            if (array_is_list($value)) {
                return '['.implode(',', array_map(self::encodeValue(...), $value)).']';
            }

            ksort($value, SORT_STRING);
            $parts = [];
            foreach ($value as $key => $v) {
                $parts[] = self::encodeString((string) $key).':'.self::encodeValue($v);
            }

            return '{'.implode(',', $parts).'}';
        }

        if (is_string($value)) {
            return self::encodeString($value);
        }

        if (is_bool($value)) {
            return $value ? 'true' : 'false';
        }

        if (is_int($value)) {
            return (string) $value;
        }

        if ($value === null) {
            return 'null';
        }

        throw new InvalidArgumentException('Tipe nilai tidak didukung canonical encoding: '.get_debug_type($value));
    }

    private static function encodeString(string $value): string
    {
        $encoded = json_encode($value, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);

        if ($encoded === false) {
            throw new InvalidArgumentException('Gagal encode string canonical.');
        }

        return $encoded;
    }
}
