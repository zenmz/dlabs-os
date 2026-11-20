<?php

namespace App\Support;

use InvalidArgumentException;

/**
 * Domain-neutral canonical encoding, hashing and ed25519 sign/verify shared by licensing, DMarket and the DWallet ledger.
 * One implementation on purpose: signed bytes must stay identical everywhere, forever. Domain tags and `object_type` vocabularies stay per subsystem.
 * Keys are hex 32-byte SEEDs (iroh::SecretKey compatible), not 64-byte libsodium secret keys.
 */
class Canonical
{
    /** Deterministic serialization: object keys sorted (SORT_STRING), lists in order, null written as `null` (never omitted). */
    public static function encode(array $data): string
    {
        return self::encodeValue($data);
    }

    public static function sha256Hex(string $bytes): string
    {
        return hash('sha256', $bytes);
    }

    /** Signed bytes: TAG || object_type || "\0" || sha256hex(canonical(payload)); payload excludes `signature`/`signatures`. */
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
     * Raw ed25519 keypair derived from a 32-byte hex seed.
     *
     * @return array{public: string, secret: string, public_hex: string}
     */
    public static function keypairFromSeed(string $secretSeedHex): array
    {
        $seed = self::hexDecode($secretSeedHex);

        if (strlen($seed) !== SODIUM_CRYPTO_SIGN_SEEDBYTES) {
            throw new InvalidArgumentException('The ed25519 seed must be 32 bytes (64 hex chars).');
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
            throw new InvalidArgumentException("Not a valid hex string: {$hex}");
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

        throw new InvalidArgumentException('Value type not supported by canonical encoding: '.get_debug_type($value));
    }

    private static function encodeString(string $value): string
    {
        $encoded = json_encode($value, JSON_UNESCAPED_UNICODE | JSON_UNESCAPED_SLASHES);

        if ($encoded === false) {
            throw new InvalidArgumentException('Failed to canonically encode string.');
        }

        return $encoded;
    }
}
