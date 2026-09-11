<?php

namespace DLabs\DMarketLicensingKit\KeyVault;

use App\Licensing\Canonical;

/**
 * "Multisig" = array M signature independen atas payload SAMA, bukan
 * algoritma threshold crypto baru (45-key-protection.md langkah 5-7).
 * Aggregator HANYA menggabungkan {key_id,signature} yang sudah dikirim
 * tiap root holder secara terpisah (QR/file removable) — TIDAK PERNAH
 * menerima atau menyimpan private key siapa pun. Hasilnya siap dipasang
 * jadi `root_signatures` dan diverifikasi via
 * `App\Licensing\Cert\RootPolicy::verifyThresholdSignatures()` (Fase 0).
 */
final class RootCeremonyAggregator
{
    /**
     * @param  array<int, array{key_id: string, signature: string}>  $signatureEntries  dikumpulkan dari tiap root holder
     * @param  array<int, array{key_id: string, pubkey: string}>  $knownKeys  daftar root_keys yang sah (dari RootPolicy)
     * @return array<int, array{key_id: string, signature: string}> hanya entri valid & unik per key_id
     */
    public static function aggregate(array $signatureEntries, array $knownKeys, string $signingBytes): array
    {
        $pubkeysById = [];
        foreach ($knownKeys as $key) {
            $pubkeysById[$key['key_id']] = $key['pubkey'];
        }

        $seenKeyIds = [];
        $aggregated = [];

        foreach ($signatureEntries as $entry) {
            $keyId = $entry['key_id'] ?? null;
            $signature = $entry['signature'] ?? null;

            if ($keyId === null || $signature === null) {
                continue;
            }

            if (isset($seenKeyIds[$keyId])) {
                continue; // dedupe — key_id yang sama tak dihitung dua kali
            }

            if (! isset($pubkeysById[$keyId])) {
                continue; // key_id di luar root_keys yang sah — diabaikan, bukan error keras
            }

            if (! Canonical::verify($signingBytes, $signature, $pubkeysById[$keyId])) {
                continue; // signature tak valid utk payload ini — diabaikan
            }

            $seenKeyIds[$keyId] = true;
            $aggregated[] = ['key_id' => $keyId, 'signature' => $signature];
        }

        return $aggregated;
    }
}
