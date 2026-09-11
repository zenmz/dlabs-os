<?php

namespace Tests\Unit\Wallet\Ledger;

use App\Wallet\Merkle\MerkleProof;
use App\Wallet\Merkle\MerkleTree;
use PHPUnit\Framework\TestCase;

/**
 * Pohon Merkle yang menopang `transactions_root` dan `account_state_root`.
 * Yang diuji bukan cuma "bisa menghasilkan hash", melainkan sifat-sifat yang
 * kalau hilang membuat root berhenti menjadi komitmen.
 */
class MerkleTreeTest extends TestCase
{
    /** @return list<string> */
    private function leaves(int $n): array
    {
        return array_map(fn (int $i) => "daun-{$i}", range(1, $n));
    }

    public function test_pohon_kosong_punya_root_yang_ditetapkan_bukan_kebetulan(): void
    {
        $root = (new MerkleTree([]))->root();

        $this->assertSame(64, strlen($root));
        $this->assertNotSame(hash('sha256', ''), $root, 'root pohon kosong tidak boleh sha256 dari string kosong');
    }

    public function test_root_stabil_untuk_isi_yang_sama(): void
    {
        $this->assertSame(
            (new MerkleTree($this->leaves(5)))->root(),
            (new MerkleTree($this->leaves(5)))->root(),
        );
    }

    public function test_urutan_daun_bagian_dari_komitmen(): void
    {
        $urut = new MerkleTree(['a', 'b', 'c']);
        $terbalik = new MerkleTree(['c', 'b', 'a']);

        // Urutan transaksi di block MENENTUKAN hasil fold — kalau root buta
        // terhadap urutan, dua block dengan hasil state berbeda bisa mengklaim
        // komitmen yang sama.
        $this->assertNotSame($urut->root(), $terbalik->root());
    }

    public function test_proof_setiap_daun_valid_pada_berbagai_ukuran(): void
    {
        foreach ([1, 2, 3, 5, 8, 9, 17] as $n) {
            $tree = new MerkleTree($this->leaves($n));
            $root = $tree->root();

            for ($i = 0; $i < $n; $i++) {
                $this->assertTrue(
                    MerkleProof::verify($this->leaves($n)[$i], $tree->proofFor($i), $root),
                    "proof gagal utk n={$n} indeks={$i}"
                );
            }
        }
    }

    public function test_proof_tidak_bisa_dipakai_untuk_daun_lain(): void
    {
        $leaves = $this->leaves(5);
        $tree = new MerkleTree($leaves);

        $this->assertFalse(
            MerkleProof::verify($leaves[3], $tree->proofFor(1), $tree->root()),
            'proof indeks 1 tidak boleh membuktikan daun indeks 3'
        );
    }

    public function test_satu_simpul_proof_diubah_membuat_verifikasi_gagal(): void
    {
        $leaves = $this->leaves(6);
        $tree = new MerkleTree($leaves);
        $path = $tree->proofFor(2);
        $path[0]['hash'] = substr_replace($path[0]['hash'], 'f', 0, 1) === $path[0]['hash']
            ? substr_replace($path[0]['hash'], '0', 0, 1)
            : substr_replace($path[0]['hash'], 'f', 0, 1);

        $this->assertFalse(MerkleProof::verify($leaves[2], $path, $tree->root()));
    }

    public function test_posisi_langkah_proof_yang_ditukar_membuat_verifikasi_gagal(): void
    {
        $leaves = $this->leaves(4);
        $tree = new MerkleTree($leaves);
        $path = $tree->proofFor(0);
        $path[0]['position'] = $path[0]['position'] === 'left' ? 'right' : 'left';

        $this->assertFalse(MerkleProof::verify($leaves[0], $path, $tree->root()));
    }

    public function test_posisi_tak_dikenal_ditolak_bukan_ditebak(): void
    {
        $tree = new MerkleTree($this->leaves(4));

        $this->assertFalse(
            MerkleProof::verify('daun-1', [['position' => 'tengah', 'hash' => str_repeat('0', 64)]], $tree->root())
        );
    }

    public function test_duplikasi_daun_terakhir_tidak_menghasilkan_root_yang_sama(): void
    {
        // Regresi kelas CVE-2012-2459. Kalau daun ganjil "digenapkan" dengan
        // menyalin yang terakhir, [a,b,c] dan [a,b,c,c] punya root identik —
        // artinya dua himpunan transaksi berbeda mengklaim `transactions_root`
        // yang sama, dan block_hash berhenti menentukan isi block.
        $this->assertNotSame(
            (new MerkleTree(['a', 'b', 'c']))->root(),
            (new MerkleTree(['a', 'b', 'c', 'c']))->root(),
        );

        $this->assertNotSame(
            (new MerkleTree(['a', 'b', 'c', 'd', 'e']))->root(),
            (new MerkleTree(['a', 'b', 'c', 'd', 'e', 'e']))->root(),
        );
    }

    public function test_hash_daun_berbeda_dari_hash_simpul_untuk_isi_yang_sama(): void
    {
        // Tanpa prefix berbeda, hash simpul internal bisa disodorkan sebagai
        // daun ("second preimage") dan proof-nya tetap lolos.
        $kiri = MerkleTree::hashLeaf('a');
        $kanan = MerkleTree::hashLeaf('b');

        $this->assertNotSame(
            MerkleTree::hashNode($kiri, $kanan),
            MerkleTree::hashLeaf($kiri.$kanan),
        );
    }

    public function test_indeks_di_luar_jangkauan_dilempar(): void
    {
        $this->expectException(\InvalidArgumentException::class);
        (new MerkleTree(['a', 'b']))->proofFor(2);
    }
}
