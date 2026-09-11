<?php

namespace Tests\Unit\Wallet\Ledger;

use App\Wallet\Ledger\Action;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Ledger\RejectedTransaction;
use App\Wallet\Ledger\State\LedgerState;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Wallet\Concerns\BuildsLedger;

/**
 * Kriteria kelulusan fase ini: **rebuild dari nol menghasilkan root yang
 * identik** dengan state yang dibangun inkremental — dibandingkan hash-nya,
 * bukan jumlah barisnya.
 *
 * Kenapa hash dan bukan jumlah baris: dua state bisa punya jumlah account dan
 * jumlah transaksi yang persis sama sementara satu angka di dalamnya berbeda.
 * Perbandingan yang menghitung baris akan hijau, dan node yang berbeda saldo
 * baru ketahuan saat ada orang yang uangnya tidak cocok.
 */
class RebuildDeterminismTest extends TestCase
{
    use BuildsLedger;

    /** @return list<PoolBlock> */
    private function chain(): array
    {
        $blok0 = $this->block(0, [
            $this->open('acct_budi'),
            $this->open('acct_rani'),
            $this->open('acct_dlabs'),
        ]);

        $blok1 = $this->block(1, [
            $this->mint('acct_budi', 9_000_000, 1),
            $this->mint('acct_rani', 2_500_000, 1),
        ], $blok0->blockHash());

        $blok2 = $this->block(2, [
            $this->transfer('acct_budi', 'acct_rani', 1_250_000, 2),
            $this->tx(Action::ExchangeLock, 'acct_rani', 2, debits: [$this->debit('acct_rani', 500_000)]),
            $this->tx(Action::KeyRotate, 'acct_dlabs', 1),
        ], $blok1->blockHash());

        $blok3 = $this->block(3, [
            $this->tx(Action::RedemptionLock, 'acct_budi', 3, debits: [$this->debit('acct_budi', 750_000)]),
            $this->tx(Action::RedemptionCommit, 'acct_budi', 4, debits: [$this->debit('acct_budi', 750_000)]),
            $this->tx(Action::AccountFreeze, 'acct_dlabs', 2),
        ], $blok2->blockHash());

        return [$blok0, $blok1, $blok2, $blok3];
    }

    public function test_rebuild_dari_nol_sama_dengan_state_inkremental(): void
    {
        $chain = $this->chain();

        // Inkremental: state disimpan lalu diteruskan blok demi blok, seperti
        // node yang hidup terus dan menerima block satu per satu.
        $inkremental = LedgerState::empty();
        foreach ($chain as $block) {
            $inkremental = LedgerFold::foldBlocks([$block], $inkremental);
        }

        // Rebuild: dari nol, seluruh chain sekaligus — seperti node yang
        // kehilangan cache-nya dan membangun ulang dari feed.
        $rebuild = LedgerFold::foldBlocks($chain);

        $this->assertSame(
            $inkremental->accountStateRoot(),
            $rebuild->accountStateRoot(),
            'root state inkremental dan rebuild wajib identik',
        );
        $this->assertSame($inkremental->circulatingSupply->toInt(), $rebuild->circulatingSupply->toInt());
        $this->assertSame($inkremental->locksTotal->toInt(), $rebuild->locksTotal->toInt());
    }

    public function test_block_yang_datang_teracak_menghasilkan_root_yang_sama_setelah_diurutkan(): void
    {
        $chain = $this->chain();
        $teracak = [$chain[2], $chain[0], $chain[3], $chain[1]];

        // Urutan datang di jaringan tidak menentukan apa pun; yang menentukan
        // adalah FIELD SIGNED `(ledger_epoch, sequence)`. `seq` kernel feed
        // sengaja tidak dipakai di sini.
        usort($teracak, fn (PoolBlock $a, PoolBlock $b) => [$a->ledgerEpoch, $a->sequence] <=> [$b->ledgerEpoch, $b->sequence]);

        $this->assertSame(
            LedgerFold::foldBlocks($chain)->accountStateRoot(),
            LedgerFold::foldBlocks($teracak)->accountStateRoot(),
        );
    }

    public function test_urutan_pembuatan_account_tidak_menggeser_root(): void
    {
        // Daun `account_state_root` diurutkan `account_id`, bukan urutan
        // kemunculan — tanpa itu, dua node yang menerima block yang sama tapi
        // memasukkan account ke peta dengan urutan berbeda akan menghasilkan
        // root berbeda dari data yang identik.
        $a = LedgerFold::foldBlocks([$this->block(0, [$this->open('acct_z'), $this->open('acct_a'), $this->open('acct_m')])]);
        $b = LedgerFold::foldBlocks([$this->block(0, [$this->open('acct_a'), $this->open('acct_m'), $this->open('acct_z')])]);

        $this->assertSame($a->accountStateRoot(), $b->accountStateRoot());
    }

    public function test_satu_transaksi_hilang_menggeser_root(): void
    {
        $chain = $this->chain();

        $this->assertNotSame(
            LedgerFold::foldBlocks($chain)->accountStateRoot(),
            LedgerFold::foldBlocks(array_slice($chain, 0, 3))->accountStateRoot(),
            'root harus bergeser kalau isinya berbeda — kalau tidak, ia tidak mengunci apa pun',
        );
    }

    public function test_block_dengan_body_tidak_cocok_root_ditolak(): void
    {
        $chain = $this->chain();
        $asli = $chain[1];

        // Header sah, isi ditukar: inilah serangan yang dibuka pemisahan
        // header/body kalau body tidak pernah dicek terhadap komitmennya.
        $palsu = new PoolBlock(
            issuerId: $asli->issuerId,
            assetSpecId: $asli->assetSpecId,
            ledgerEpoch: $asli->ledgerEpoch,
            sequence: $asli->sequence,
            prevBlockHash: $asli->prevBlockHash,
            createdAt: $asli->createdAt,
            trustDirectoryCheckpointRef: $asli->trustDirectoryCheckpointRef,
            policyBundleHash: $asli->policyBundleHash,
            transactionsRoot: $asli->transactionsRoot,
            transactions: [$this->mint('acct_budi', 999_000_000, 1)],
        );

        $this->assertFalse($palsu->bodyMatchesRoot());

        try {
            LedgerFold::foldBlocks([$chain[0], $palsu]);
            $this->fail('block dengan body tak cocok root seharusnya ditolak');
        } catch (RejectedTransaction $e) {
            $this->assertSame(RejectedTransaction::BODY_ROOT_MISMATCH, $e->reason);
        }
    }

    public function test_block_yang_melompati_sequence_ditolak(): void
    {
        $chain = $this->chain();

        try {
            LedgerFold::foldBlocks([$chain[0], $chain[2]]);
            $this->fail('sequence yang melompat seharusnya ditolak');
        } catch (RejectedTransaction $e) {
            $this->assertSame(RejectedTransaction::BLOCK_SEQUENCE_GAP, $e->reason);
        }
    }
}
