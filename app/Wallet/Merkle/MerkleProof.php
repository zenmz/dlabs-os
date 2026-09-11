<?php

namespace App\Wallet\Merkle;

/**
 * Verifikasi jalur audit — sengaja **tanpa dependensi apa pun ke ledger**.
 * Kelas ini hanya menerima data daun, jalur, dan root yang diklaim; ia tidak
 * tahu apa itu account, saldo, atau block, dan tidak boleh tahu.
 *
 * Itu bukan kerapian melainkan syarat: janji di 30-asset-chain-schema.md
 * §Canonical transaction adalah "siapa pun yang punya `block_hash` bisa
 * memverifikasi satu transaksi **tanpa akses seluruh isi ledger**". Kalau
 * verifikatornya perlu menyentuh state, janji itu batal. Penjaga strukturalnya
 * ada di tests/Unit/Wallet/Ledger/InclusionProofTest.
 */
final class MerkleProof
{
    /**
     * @param  list<array{position: string, hash: string}>  $path
     */
    public static function verify(string $leafData, array $path, string $expectedRootHex): bool
    {
        try {
            $computed = self::rootFrom($leafData, $path);
        } catch (\InvalidArgumentException) {
            return false;
        }

        return hash_equals($expectedRootHex, $computed);
    }

    /**
     * @param  list<array{position: string, hash: string}>  $path
     */
    public static function rootFrom(string $leafData, array $path): string
    {
        $current = MerkleTree::hashLeaf($leafData);

        foreach ($path as $step) {
            if (! isset($step['position'], $step['hash'])) {
                throw new \InvalidArgumentException('Langkah proof tidak lengkap.');
            }

            $current = match ($step['position']) {
                'left' => MerkleTree::hashNode($step['hash'], $current),
                'right' => MerkleTree::hashNode($current, $step['hash']),
                // Posisi yang tidak dikenal TIDAK boleh diperlakukan sebagai
                // salah satu sisi secara diam-diam: itu membuat proof ambigu,
                // dan ambiguitas di jalur bukti adalah lubang, bukan toleransi.
                default => throw new \InvalidArgumentException("Posisi proof tak dikenal: {$step['position']}."),
            };
        }

        return $current;
    }
}
