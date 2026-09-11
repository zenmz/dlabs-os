<?php

namespace App\Wallet\KeyVault;

use App\Support\Canonical;
use App\Wallet\AccountId;
use InvalidArgumentException;
use SensitiveParameter;

/**
 * Tiga signing key ed25519 holder (12-wallet-creation.md §Komponen key), dalam
 * bentuk **seed 32-byte hex** — sama seperti seluruh kunci di repo ini, supaya
 * kompatibel `iroh::SecretKey`.
 *
 * | Key | Fungsi | Umur |
 * |---|---|---|
 * | `master` | menetapkan account, mengotorisasi rotasi spend key | seumur account |
 * | `spend` | menandatangani intent harian | berganti tiap rotasi/restore |
 * | `recovery` | bagian recovery quorum (opsional) | seumur account |
 *
 * Kelas ini **bukan** `SignedStruct` dan sengaja tidak punya `payload()`: satu-
 * satunya cara materi privat bocor ke jaringan adalah lewat objek yang punya
 * bentuk serialisasi, jadi bentuk itu tidak disediakan sama sekali. Yang boleh
 * menyeberang cuma {@see self::publicKeys()}.
 *
 * `spend` boleh null: itu keadaan sah tepat setelah recovery package dibuka di
 * device baru, sebelum spend key barunya diterbitkan
 * ({@see self::withNewSpendKey()}). Recovery package memang tidak pernah membawa
 * spend key — restore selalu menerbitkan yang baru dan me-retire yang lama.
 */
final readonly class WalletKeyBundle
{
    public function __construct(
        public string $accountId,
        #[SensitiveParameter] public string $masterSeedHex,
        #[SensitiveParameter] public ?string $spendSeedHex,
        #[SensitiveParameter] public ?string $recoverySeedHex,
        public int $keyVersion,
        public int $createdAt,
    ) {
        foreach (['master' => $masterSeedHex, 'spend' => $spendSeedHex, 'recovery' => $recoverySeedHex] as $name => $seed) {
            if ($seed !== null && (strlen($seed) !== 64 || ! ctype_xdigit($seed))) {
                throw new InvalidArgumentException("Seed `{$name}` harus 32 byte hex.");
            }
        }

        // `account_id ≡ sha256(domain || master pubkey)` dicek di tempat kunci
        // itu lahir, bukan cuma saat binding diterbitkan. Bundle yang account-nya
        // tak cocok master key-nya adalah bundle yang tak akan pernah bisa
        // dipakai — lebih baik berisik sekarang daripada saat registrasi.
        if (! AccountId::matches($accountId, Canonical::keypairFromSeed($masterSeedHex)['public_hex'])) {
            throw new InvalidArgumentException('account_id bundle bukan turunan master pubkey-nya.');
        }
    }

    /** Bundle baru dari entropi OS. */
    public static function generate(int $createdAt, bool $enrollRecoveryKey = true): self
    {
        $master = bin2hex(random_bytes(32));

        return new self(
            accountId: AccountId::derive(Canonical::keypairFromSeed($master)['public_hex']),
            masterSeedHex: $master,
            spendSeedHex: bin2hex(random_bytes(32)),
            recoverySeedHex: $enrollRecoveryKey ? bin2hex(random_bytes(32)) : null,
            keyVersion: 1,
            createdAt: $createdAt,
        );
    }

    /**
     * Satu-satunya bentuk bundle yang boleh menyeberang keluar device.
     *
     * @return array{wallet_master_pubkey: string, active_spend_pubkey: ?string, recovery_pubkey: ?string, key_version: int}
     */
    public function publicKeys(): array
    {
        return [
            'wallet_master_pubkey' => Canonical::keypairFromSeed($this->masterSeedHex)['public_hex'],
            'active_spend_pubkey' => $this->spendSeedHex === null
                ? null
                : Canonical::keypairFromSeed($this->spendSeedHex)['public_hex'],
            'recovery_pubkey' => $this->recoverySeedHex === null
                ? null
                : Canonical::keypairFromSeed($this->recoverySeedHex)['public_hex'],
            'key_version' => $this->keyVersion,
        ];
    }

    public function hasRecoveryKey(): bool
    {
        return $this->recoverySeedHex !== null;
    }

    /**
     * Spend key baru + `key_version` naik. Dipakai rotasi biasa maupun restore
     * di device baru; `account_id` dan master key **tidak pernah** berubah —
     * kalau berubah, itu account lain, bukan wallet yang sama.
     */
    public function withNewSpendKey(#[SensitiveParameter] ?string $seedHex = null): self
    {
        return new self(
            $this->accountId,
            $this->masterSeedHex,
            $seedHex ?? bin2hex(random_bytes(32)),
            $this->recoverySeedHex,
            $this->keyVersion + 1,
            $this->createdAt,
        );
    }

    /** Salinan tanpa spend key — bentuk yang masuk recovery package. */
    public function withoutSpendKey(): self
    {
        return new self(
            $this->accountId,
            $this->masterSeedHex,
            null,
            $this->recoverySeedHex,
            $this->keyVersion,
            $this->createdAt,
        );
    }

    /**
     * Materi privat untuk dienkripsi. `private` supaya tidak bisa dipanggil dari
     * luar paket vault; {@see BundleCodec} satu-satunya pemakainya.
     *
     * @internal
     *
     * @return array<string, mixed>
     */
    public function secretMaterial(): array
    {
        return [
            'schema_version' => 1,
            'account_id' => $this->accountId,
            'master_private_key' => $this->masterSeedHex,
            'spend_private_key' => $this->spendSeedHex,
            'recovery_private_key' => $this->recoverySeedHex,
            'key_version' => $this->keyVersion,
            'created_at' => $this->createdAt,
        ];
    }

    /** @param  array<string, mixed>  $material */
    public static function fromSecretMaterial(array $material): self
    {
        return new self(
            $material['account_id'],
            $material['master_private_key'],
            $material['spend_private_key'] ?? null,
            $material['recovery_private_key'] ?? null,
            $material['key_version'],
            $material['created_at'],
        );
    }
}
