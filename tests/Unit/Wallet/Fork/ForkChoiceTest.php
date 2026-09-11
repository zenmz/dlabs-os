<?php

namespace Tests\Unit\Wallet\Fork;

use App\Wallet\Ledger\Fork\CanonicalView;
use App\Wallet\Ledger\Fork\ForkChoice;
use App\Wallet\Ledger\PoolBlock;
use PHPUnit\Framework\TestCase;

/**
 * Fork-choice plugin — pekerjaan yang kernel sengaja tidak lakukan.
 *
 * Aturan yang diuji di sini adalah aturan yang paling mudah "diperbaiki" jadi
 * salah oleh orang berikutnya: memilih cabang terpanjang. Di chain
 * single-issuer, memanjangkan cabang tidak memerlukan biaya apa pun, jadi
 * aturan terpanjang menyerahkan pilihan sepenuhnya kepada pihak yang sedang
 * berbohong.
 */
class ForkChoiceTest extends TestCase
{
    public function test_rantai_lurus_terbaca_lengkap_sampai_head(): void
    {
        $chain = $this->chain(3);

        $view = ForkChoice::compute($chain);

        $this->assertSame(CanonicalView::STOP_HEAD, $view->stopReason);
        $this->assertCount(3, $view->blocks);
        $this->assertSame(2, $view->head()?->sequence);
        $this->assertTrue($view->isComplete());
    }

    public function test_fork_menghentikan_finalitas_dan_tak_memilih_cabang(): void
    {
        $chain = $this->chain(3);
        $blocks = array_values($chain);

        // Kembaran block sequence 2: isi sama, `created_at` beda satu detik —
        // bentuk equivocation yang paling sulit dibedakan dengan mata.
        $twin = new PoolBlock(
            issuerId: 'issuer_a',
            assetSpecId: 'au-999-9',
            ledgerEpoch: 1,
            sequence: 2,
            prevBlockHash: $blocks[1]->blockHash(),
            createdAt: $blocks[2]->createdAt + 1,
            trustDirectoryCheckpointRef: 'tdcheckpoint_2',
            policyBundleHash: 'policy_v1',
            transactionsRoot: $blocks[2]->transactionsRoot,
        );

        $chain[$twin->blockHash()] = $twin;

        $view = ForkChoice::compute($chain);

        $this->assertTrue($view->isForked());
        $this->assertSame(2, $view->stoppedAtSequence);

        // Berhenti SEBELUM slot yang bercabang: dua block terakhir yang tak
        // ambigu tetap dipakai, yang ketiga tidak. Bukan "pilih salah satu",
        // bukan pula "buang semuanya".
        $this->assertCount(2, $view->blocks);
        $this->assertSame(1, $view->head()?->sequence);
        $this->assertFalse($view->isComplete());

        // Kedua cabang tetap disebut namanya — itu bahan `fork_evidence` (F6).
        $branches = ForkChoice::forkedSlots($chain);
        $this->assertArrayHasKey('1:2', $branches);
        $this->assertCount(2, $branches['1:2']);
    }

    public function test_sequence_yang_melompat_berhenti_bukan_dilompati(): void
    {
        $chain = $this->chain(3);
        $blocks = array_values($chain);

        // Buang block tengah: yang tersisa adalah 0 dan 2.
        unset($chain[$blocks[1]->blockHash()]);

        $view = ForkChoice::compute($chain);

        $this->assertSame(CanonicalView::STOP_GAP, $view->stopReason);
        $this->assertCount(1, $view->blocks);
    }

    public function test_prev_yang_menunjuk_induk_lain_berhenti_sebagai_tautan_putus(): void
    {
        $genesis = $this->genesis();

        $anak = new PoolBlock(
            issuerId: 'issuer_a',
            assetSpecId: 'au-999-9',
            ledgerEpoch: 1,
            sequence: 1,
            // Sequence rapi, induknya bukan block kita. Ini chain LAIN yang
            // kebetulan bernomor cocok — dan menerimanya berarti melipat state
            // dari dua sejarah yang berbeda.
            prevBlockHash: str_repeat('ff', 32),
            createdAt: 1_767_400_100,
            trustDirectoryCheckpointRef: 'tdcheckpoint_1',
            policyBundleHash: 'policy_v1',
            transactionsRoot: $genesis->transactionsRoot,
        );

        $view = ForkChoice::compute([
            $genesis->blockHash() => $genesis,
            $anak->blockHash() => $anak,
        ]);

        $this->assertSame(CanonicalView::STOP_BROKEN_LINK, $view->stopReason);
        $this->assertCount(1, $view->blocks);
    }

    public function test_store_kosong_bukan_galat(): void
    {
        $view = ForkChoice::compute([]);

        $this->assertSame([], $view->blocks);
        $this->assertTrue($view->isComplete());
        $this->assertNull($view->head());
    }

    /** @return array<string, PoolBlock> */
    private function chain(int $panjang): array
    {
        $blocks = [];
        $prev = null;

        for ($i = 0; $i < $panjang; $i++) {
            $block = new PoolBlock(
                issuerId: 'issuer_a',
                assetSpecId: 'au-999-9',
                ledgerEpoch: 1,
                sequence: $i,
                prevBlockHash: $prev,
                createdAt: 1_767_400_000 + $i,
                trustDirectoryCheckpointRef: "tdcheckpoint_{$i}",
                policyBundleHash: 'policy_v1',
                transactionsRoot: PoolBlock::rootOf([]),
            );

            $blocks[$block->blockHash()] = $block;
            $prev = $block->blockHash();
        }

        return $blocks;
    }

    private function genesis(): PoolBlock
    {
        return array_values($this->chain(1))[0];
    }
}
