<?php

namespace Tests\Unit\Wallet\Ledger;

use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\TransactionInclusionProof;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsLedger;

/**
 * `TransactionInclusionProof` — bukti untuk SATU transaksi, diverifikasi oleh
 * pihak yang tidak punya akses ke isi ledger.
 */
class InclusionProofTest extends TestCase
{
    use BuildsLedger;

    private function blockPenuh(): PoolBlock
    {
        return $this->block(1, [
            $this->transfer('acct_budi', 'acct_rani', 1_000_000, 2),
            $this->mint('acct_sari', 3_000_000, 1),
            $this->transfer('acct_rani', 'acct_dedi', 250_000, 5),
            $this->tx(Action::KeyRotate, 'acct_dlabs', 3),
            $this->transfer('acct_dedi', 'acct_budi', 50_000, 2),
        ], str_repeat('c3', 32));
    }

    public function test_setiap_transaksi_di_block_dapat_dibuktikan(): void
    {
        $block = $this->blockPenuh();

        foreach ($block->transactions as $i => $tx) {
            $proof = TransactionInclusionProof::forIndex($block, $i);

            $this->assertTrue(
                $proof->verify($block->transactionsRoot, $block->blockHash(), $tx->payload()),
                "proof gagal utk transaksi indeks {$i}"
            );
        }
    }

    public function test_verifikasi_hanya_butuh_header_dan_payload_transaksi_sendiri(): void
    {
        $block = $this->blockPenuh();
        $proof = TransactionInclusionProof::forIndex($block, 2);

        // Yang diserahkan ke verifier: `transactions_root` + `block_hash` dari
        // HEADER, dan payload transaksi milik si pemohon sendiri. Transaksi
        // orang lain tidak ikut ke mana-mana — itulah gunanya pemisahan
        // header/body.
        $root = $block->transactionsRoot;
        $hash = $block->blockHash();
        $payload = $block->transactions[2]->payload();

        $this->assertTrue($proof->verify($root, $hash, $payload));
    }

    public function test_payload_yang_diubah_satu_angka_ditolak(): void
    {
        $block = $this->blockPenuh();
        $proof = TransactionInclusionProof::forIndex($block, 0);

        $payload = $block->transactions[0]->payload();
        $payload['debits'][0]['fine_mg'] += 1;

        $this->assertFalse($proof->verify($block->transactionsRoot, $block->blockHash(), $payload));
    }

    public function test_proof_transaksi_lain_ditolak(): void
    {
        $block = $this->blockPenuh();
        $proof = TransactionInclusionProof::forIndex($block, 0);

        $this->assertFalse(
            $proof->verify($block->transactionsRoot, $block->blockHash(), $block->transactions[1]->payload()),
            'proof untuk transaksi 0 tidak boleh membuktikan transaksi 1'
        );
    }

    public function test_proof_dari_block_lain_ditolak(): void
    {
        $block = $this->blockPenuh();
        $lain = $this->block(2, [$this->transfer('acct_budi', 'acct_rani', 7_000, 9)], $block->blockHash());
        $proof = TransactionInclusionProof::forIndex($block, 0);

        $this->assertFalse($proof->verify($lain->transactionsRoot, $lain->blockHash(), $block->transactions[0]->payload()));
    }

    public function test_block_hash_yang_tak_cocok_ditolak_sebelum_merkle_dihitung(): void
    {
        $block = $this->blockPenuh();
        $proof = TransactionInclusionProof::forIndex($block, 0);

        $this->assertFalse(
            $proof->verify($block->transactionsRoot, str_repeat('00', 32), $block->transactions[0]->payload()),
        );
    }

    public function test_verifikator_tidak_menyentuh_state_ledger(): void
    {
        // Penjaga struktural, bukan janji di komentar: begitu verifikator
        // butuh membuka state, klaim "tanpa akses seluruh isi ledger" batal —
        // dan itu batalnya diam-diam, karena test fungsional tetap hijau.
        $sumber = file_get_contents(dirname(__DIR__, 4).'/app/Wallet/Ledger/TransactionInclusionProof.php');
        $kode = preg_replace('#/\*\*.*?\*/#s', '', $sumber);

        foreach (['LedgerState', 'LedgerFold', 'AccountState', 'DB::', 'Model'] as $terlarang) {
            $this->assertStringNotContainsString(
                $terlarang,
                $kode,
                "TransactionInclusionProof menyentuh `{$terlarang}` — verifikator inclusion proof wajib buta terhadap ledger",
            );
        }
    }
}
