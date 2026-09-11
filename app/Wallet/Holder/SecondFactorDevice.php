<?php

namespace App\Wallet\Holder;

use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Device kedua untuk transaksi di atas threshold
 * (12-wallet-creation.md §Second-factor device).
 *
 * **Model asymmetric, bukan shared-secret ala token bank.** Device kedua
 * menyimpan keypair sendiri yang tak pernah meninggalkannya; verifier cuma perlu
 * `public_key` yang didaftarkan sekali. Tidak ada secret hidup yang harus dijaga
 * di sisi issuer — itu perbedaan mendasar dari HOTP/TOTP, yang mensyaratkan
 * secret yang sama tersimpan di kedua ujung dan karenanya bisa bocor dari ujung
 * yang tidak dipegang holder.
 *
 * `registration_signature` dibuat `spend_key` holder yang **sudah aktif**: device
 * kedua tidak bisa didaftarkan oleh siapa pun yang belum menguasai wallet-nya.
 */
final readonly class SecondFactorDevice extends SignedStruct
{
    public function __construct(
        public string $deviceId,
        public string $accountId,
        public string $publicKey,
        public int $registeredAt,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_SECOND_FACTOR_DEVICE;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'device_id' => $this->deviceId,
            'account_id' => $this->accountId,
            'public_key' => $this->publicKey,
            'registered_at' => $this->registeredAt,
        ];
    }
}
