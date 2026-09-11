<?php

namespace App\Wallet\Holder;

use App\Support\Canonical;

/**
 * Jawaban Device B atas challenge (12-wallet-creation.md §Second-factor device).
 *
 * Bukan `SignedStruct`: yang ditandatangani di sini adalah **challenge itu
 * sendiri** (byte mentah), bukan payload berdomain — Device B sengaja dibuat
 * sesederhana mungkin (memindai, menampilkan ringkasan, menandatangani satu
 * hash) supaya permukaan serangnya kecil dan bisa jalan di perangkat tanpa
 * radio.
 */
final readonly class SecondFactorSignature
{
    public function __construct(
        public string $deviceId,
        public string $challenge,
        public string $signature,
    ) {}

    public function validFor(SecondFactorDevice $device): bool
    {
        if ($device->deviceId !== $this->deviceId) {
            return false;
        }

        return Canonical::verify($this->challenge, $this->signature, $device->publicKey);
    }
}
