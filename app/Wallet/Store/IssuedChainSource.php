<?php

namespace App\Wallet\Store;

use App\Wallet\Ledger\Fork\CanonicalView;
use App\Wallet\Ledger\LedgerTransaction;
use Illuminate\Support\Facades\DB;

/**
 * Chain yang diterbitkan node ini sendiri (`dwallet_blocks`).
 *
 * Selalu `STOP_HEAD`: tabel itu punya `UNIQUE(issuer_id, ledger_epoch,
 * sequence)`, jadi fork mustahil ada di sana — percobaannya gagal di titik
 * tulis. Itu bukan asumsi yang dipinjam, melainkan constraint yang bisa
 * ditunjuk.
 */
final class IssuedChainSource implements LedgerBlockSource
{
    public function canonicalView(string $issuerId): CanonicalView
    {
        $rows = DB::table('dwallet_blocks')
            ->where('issuer_id', $issuerId)
            ->orderBy('ledger_epoch')
            ->orderBy('sequence')
            ->get();

        $blocks = [];

        foreach ($rows as $row) {
            $header = json_decode($row->header, true);

            $transactions = DB::table('dwallet_ledger_transactions')
                ->where('block_hash', $row->block_hash)
                ->orderBy('position')
                ->get()
                ->map(fn ($tx) => LedgerTransaction::fromPayload(json_decode($tx->payload, true)))
                ->all();

            $blocks[] = BlockHydrator::fromHeader($header, $transactions);
        }

        return new CanonicalView($blocks, CanonicalView::STOP_HEAD, $blocks === [] ? null : $blocks[count($blocks) - 1]->sequence);
    }
}
