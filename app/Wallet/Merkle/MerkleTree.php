<?php

namespace App\Wallet\Merkle;

use App\Support\Canonical;
use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;
use InvalidArgumentException;

/**
 * Merkle tree **sungguhan** (RFC 6962) untuk `transactions_root` dan
 * `account_state_root` — bukan hash agregat atas daftar hash terurut.
 *
 * Bedanya bukan gaya: hash agregat cuma bisa menjawab "apakah seluruh daftar ini
 * yang di-commit", sedangkan yang dijanjikan ke holder di
 * 30-asset-chain-schema.md §Canonical transaction adalah `TransactionInclusionProof`
 * — bukti untuk SATU transaksi tanpa perlu melihat transaksi orang lain. Itu
 * mustahil tanpa pohon.
 *
 * Dua keputusan bentuk, keduanya soal keamanan:
 *
 * 1. **Daun ganjil TIDAK diduplikasi.** Trik "salin daun terakhir supaya genap"
 *    (dipakai Bitcoin) membuat dua daftar transaksi yang berbeda menghasilkan
 *    root yang sama — CVE-2012-2459. Di ledger kepemilikan logam itu berarti
 *    dua himpunan transaksi berbeda bisa mengklaim `transactions_root` yang
 *    sama, dan `block_hash` tidak lagi menentukan isi block. RFC 6962 membelah
 *    di pangkat-dua terbesar < n, jadi tidak pernah ada daun sintetis.
 * 2. **Prefix daun berbeda dari prefix simpul** (0x00 vs 0x01), keduanya
 *    di-tag domain DWallet. Tanpa itu, sebuah hash simpul internal bisa
 *    disodorkan sebagai daun ("second preimage") dan proof-nya tetap lolos.
 *
 * Semua hash dikembalikan sebagai hex lowercase — sama seperti `contentHash()`
 * di {@see SignedStruct}, supaya tak ada dua konvensi hidup bareng.
 */
final class MerkleTree
{
    private const string LEAF_PREFIX = "\x00";

    private const string NODE_PREFIX = "\x01";

    /**
     * Daun-daun pohon, apa adanya (belum di-hash), urut posisi.
     *
     * @var list<string>
     */
    private array $leaves;

    /** @param  list<string>  $leaves  data daun mentah; urutannya BAGIAN dari komitmen */
    public function __construct(array $leaves)
    {
        if (! array_is_list($leaves)) {
            throw new InvalidArgumentException('Daun Merkle harus list berurut — urutan adalah bagian dari komitmen.');
        }

        $this->leaves = $leaves;
    }

    /**
     * Bangun pohon dari struktur apa pun yang bisa di-encode kanonik (mis.
     * payload akun). Encoding kanoniknya yang jadi daun, bukan `json_encode`
     * biasa — supaya urutan key tak pernah menggeser root.
     *
     * @param  list<array<string, mixed>>  $payloads
     */
    public static function ofPayloads(array $payloads): self
    {
        return new self(array_map(Canonical::encode(...), $payloads));
    }

    public function size(): int
    {
        return count($this->leaves);
    }

    /**
     * Root pohon kosong ditetapkan eksplisit `sha256(TAG)` — bukan
     * `sha256("")` yang kebetulan, dan bukan string kosong. Block tanpa
     * transaksi itu sah (mis. block checkpoint murni), jadi nilainya harus
     * punya definisi, bukan diserahkan ke implementasi.
     */
    public function root(): string
    {
        if ($this->leaves === []) {
            return Canonical::sha256Hex(DomainSeparation::TAG);
        }

        return $this->rootOf($this->leaves);
    }

    /**
     * Jalur audit untuk daun ke-$index: daftar simpul saudara dari bawah ke
     * atas, tiap langkah menyebut posisinya (`left`/`right`) — posisi wajib
     * ikut, kalau tidak, proof bisa dipakai ulang di indeks lain.
     *
     * @return list<array{position: string, hash: string}>
     */
    public function proofFor(int $index): array
    {
        if ($index < 0 || $index >= count($this->leaves)) {
            throw new InvalidArgumentException("Indeks daun di luar jangkauan: {$index}.");
        }

        return $this->pathOf($this->leaves, $index);
    }

    public function leafHash(int $index): string
    {
        if ($index < 0 || $index >= count($this->leaves)) {
            throw new InvalidArgumentException("Indeks daun di luar jangkauan: {$index}.");
        }

        return self::hashLeaf($this->leaves[$index]);
    }

    public static function hashLeaf(string $data): string
    {
        return Canonical::sha256Hex(DomainSeparation::TAG.self::LEAF_PREFIX.$data);
    }

    public static function hashNode(string $leftHex, string $rightHex): string
    {
        return Canonical::sha256Hex(DomainSeparation::TAG.self::NODE_PREFIX.$leftHex.$rightHex);
    }

    /** @param  list<string>  $leaves */
    private function rootOf(array $leaves): string
    {
        $n = count($leaves);

        if ($n === 1) {
            return self::hashLeaf($leaves[0]);
        }

        $k = self::splitPoint($n);

        return self::hashNode(
            $this->rootOf(array_slice($leaves, 0, $k)),
            $this->rootOf(array_slice($leaves, $k)),
        );
    }

    /**
     * @param  list<string>  $leaves
     * @return list<array{position: string, hash: string}>
     */
    private function pathOf(array $leaves, int $index): array
    {
        $n = count($leaves);

        if ($n === 1) {
            return [];
        }

        $k = self::splitPoint($n);

        if ($index < $k) {
            $path = $this->pathOf(array_slice($leaves, 0, $k), $index);
            $path[] = ['position' => 'right', 'hash' => $this->rootOf(array_slice($leaves, $k))];

            return $path;
        }

        $path = $this->pathOf(array_slice($leaves, $k), $index - $k);
        $path[] = ['position' => 'left', 'hash' => $this->rootOf(array_slice($leaves, 0, $k))];

        return $path;
    }

    /** Pangkat dua terbesar yang lebih kecil dari $n (RFC 6962 §2.1). */
    private static function splitPoint(int $n): int
    {
        $k = 1;
        while ($k * 2 < $n) {
            $k *= 2;
        }

        return $k;
    }
}
