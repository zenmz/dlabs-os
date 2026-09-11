<?php

namespace DLabs\DMarketLicensingKit\KeyVault;

/**
 * Envelope key file di disk (45-key-protection.md) — private key TIDAK
 * PERNAH ada di sini plaintext, hanya `cipher.ciphertext` (AEAD). Format
 * disimpan sbg JSON via toJson()/fromJson().
 */
final readonly class KeyEnvelope
{
    public const string ROLE_OPERATIONAL_ADMIN = 'operational-admin';

    public const string ROLE_RESELLER = 'reseller';

    public const string ROLE_RELEASE_SIGNER = 'release-signer';

    public const string ROLE_ROOT_SHARE = 'root-share';

    /** Buyer — menandatangani OrderRequest/PaymentReported (order protocol Fase 6B). BUKAN identitas P2P endpoint (lihat 35-order-protocol.md). */
    public const string ROLE_BUYER = 'buyer';

    /**
     * Merchant marketplace — menandatangani `Listing` barang fisik
     * (52-marketplace/00-listing-and-seller.md). BUKAN identitas P2P endpoint:
     * private key iroh cuma hidup di daemon, jadi identitas penjual = key ini,
     * dan klaim endpoint-nya terbukti operasional saat ada yang men-dial-nya.
     */
    public const string ROLE_MERCHANT = 'merchant';

    public function __construct(
        public int $formatVersion,
        public string $keyRole,
        public string $networkId,
        public string $publicKeyHex,
        public KdfParams $kdf,
        public CipherEnvelope $cipher,
    ) {}

    /** Field yang mengikat integritas cipher via AAD — TANPA nonce/ciphertext itu sendiri. */
    public function aadPayload(): array
    {
        return [
            'format_version' => $this->formatVersion,
            'key_role' => $this->keyRole,
            'network_id' => $this->networkId,
            'public_key' => $this->publicKeyHex,
            'kdf' => $this->kdf->toArray(),
        ];
    }

    public function toArray(): array
    {
        return [
            'format_version' => $this->formatVersion,
            'key_role' => $this->keyRole,
            'network_id' => $this->networkId,
            'public_key' => $this->publicKeyHex,
            'kdf' => $this->kdf->toArray(),
            'cipher' => $this->cipher->toArray(),
        ];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            formatVersion: $data['format_version'],
            keyRole: $data['key_role'],
            networkId: $data['network_id'],
            publicKeyHex: $data['public_key'],
            kdf: KdfParams::fromArray($data['kdf']),
            cipher: CipherEnvelope::fromArray($data['cipher']),
        );
    }

    public function toJson(): string
    {
        return json_encode($this->toArray(), JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES);
    }

    public static function fromJson(string $json): self
    {
        return self::fromArray(json_decode($json, true));
    }
}
