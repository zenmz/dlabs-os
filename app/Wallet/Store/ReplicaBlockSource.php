<?php

namespace App\Wallet\Store;

use App\Wallet\Ledger\Fork\CanonicalView;
use App\Wallet\Ledger\Fork\ForkChoice;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;
use App\Wallet\Store\Models\ReplicaBlockRecord;
use App\Wallet\Store\Models\ReplicaTransactionRecord;

/**
 * Cabang canonical dari block yang DIDENGAR node ini — hasil
 * {@see ForkChoice}, termasuk kemungkinan "tak satu pun cabang final".
 */
final class ReplicaBlockSource implements LedgerBlockSource
{
    public function canonicalView(string $issuerId): CanonicalView
    {
        return ForkChoice::compute($this->heardBlocks($issuerId));
    }

    /** @return array<string, PoolBlock> block_hash → block */
    public function heardBlocks(string $issuerId): array
    {
        $records = ReplicaBlockRecord::query()->where('issuer_id', $issuerId)->get();

        $bodies = ReplicaTransactionRecord::query()
            ->whereIn('block_hash', $records->pluck('block_hash'))
            ->orderBy('position')
            ->get()
            ->groupBy('block_hash');

        $blocks = [];

        foreach ($records as $record) {
            $transactions = ($bodies[$record->block_hash] ?? collect())
                ->map(fn (ReplicaTransactionRecord $tx) => LedgerTransaction::fromPayload($tx->payload))
                ->all();

            $blocks[$record->block_hash] = BlockHydrator::fromHeader($record->header, $transactions);
        }

        return $blocks;
    }
}
