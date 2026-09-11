<?php

namespace App\Wallet\KeyVault;

use DLabs\DMarketLicensingKit\KeyVault\KdfParams;
use InvalidArgumentException;

/**
 * Envelope terenkripsi di disk: metadata publik + ciphertext. Metadata-nya
 * sengaja terbaca tanpa passphrase (account_id, master pubkey) supaya sebuah
 * paket bisa dikenali milik siapa sebelum dibuka — dan justru karena itu ia
 * ikut sebagai AAD, sehingga metadata yang diubah membuat dekripsi gagal, bukan
 * menghasilkan bundle yang salah alamat.
 */
final readonly class SealedBundle
{
    public const int FORMAT_VERSION = 1;

    public function __construct(
        public int $formatVersion,
        public BundlePurpose $purpose,
        public string $accountId,
        public string $walletMasterPubkey,
        public bool $machineBound,
        public KdfParams $kdf,
        public string $nonceHex,
        public string $ciphertextHex,
    ) {}

    /** @return array<string, mixed> field yang ikut sebagai AAD (tanpa nonce/ciphertext) */
    public function aadFields(): array
    {
        return [
            'format_version' => $this->formatVersion,
            'purpose' => $this->purpose->value,
            'account_id' => $this->accountId,
            'wallet_master_pubkey' => $this->walletMasterPubkey,
            'machine_bound' => $this->machineBound,
            'kdf' => $this->kdf->toArray(),
        ];
    }

    public function toJson(): string
    {
        return json_encode(
            $this->aadFields() + ['nonce' => $this->nonceHex, 'ciphertext' => $this->ciphertextHex],
            JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES,
        );
    }

    public static function fromJson(string $json): self
    {
        $data = json_decode($json, true);

        if (! is_array($data) || ! isset($data['purpose'], $data['account_id'], $data['nonce'], $data['ciphertext'])) {
            throw new InvalidArgumentException('Envelope wallet tidak dapat dibaca.');
        }

        return new self(
            formatVersion: $data['format_version'],
            purpose: BundlePurpose::from($data['purpose']),
            accountId: $data['account_id'],
            walletMasterPubkey: $data['wallet_master_pubkey'],
            machineBound: $data['machine_bound'],
            kdf: KdfParams::fromArray($data['kdf']),
            nonceHex: $data['nonce'],
            ciphertextHex: $data['ciphertext'],
        );
    }
}
