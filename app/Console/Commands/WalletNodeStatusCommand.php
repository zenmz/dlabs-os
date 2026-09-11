<?php

namespace App\Console\Commands;

use App\Wallet\Ledger\Fork\ForkChoice;
use App\Wallet\Ledger\LedgerFold;
use App\Wallet\Store\Models\QuarantinedEventRecord;
use App\Wallet\Store\ReplicaBlockSource;
use App\Wallet\Transport\SpendGate;
use App\Wallet\Transport\WalletTopic;
use App\Wallet\WalletNode;
use Illuminate\Console\Command;

/**
 * Apa yang node INI ketahui tentang pool — dan sejak kapan.
 *
 * Dibuat untuk dibaca dari luar container di harness multi-node: kriteria F3
 * berbunyi "semua peer resolve wallet owner konsisten", dan cara memeriksanya
 * adalah menanyai tiap peer secara terpisah lalu membandingkan jawabannya.
 * Membandingkan isi database lewat SQL akan menguji tabel; ini menguji apa yang
 * benar-benar disimpulkan node dari apa yang ia dengar.
 *
 * Keluarannya JSON karena pembacanya skrip, bukan mata.
 */
class WalletNodeStatusCommand extends Command
{
    protected $signature = 'dwallet:status';

    protected $description = 'Ringkasan keadaan node DWallet: canonical head, fork, freshness, dan saldo turunan';

    public function handle(WalletNode $node): int
    {
        $now = time();
        $issuerId = $node->issuerId();
        $view = $node->rebuilder()->canonicalView($issuerId);
        $state = LedgerFold::foldBlocks($view->blocks);
        $stale = $node->freshness()->isStale($node->ledgerFeedId(), $now);
        $directory = $node->directory();
        $head = $view->head()?->sequence;

        $accounts = [];

        foreach ($state->accounts as $account) {
            $gate = SpendGate::evaluate($account, $view, $stale, $directory->membershipNow($account->memberId));

            $accounts[] = [
                'account_id' => $account->accountId,
                'member_id' => $account->memberId,
                'status' => $account->status->value,
                'available_fine_mg' => (string) $account->available()->toInt(),
                'spendable' => $gate->spendable,
                'spend_blocked_reason' => $gate->reason,
            ];
        }

        $this->line(json_encode([
            'role' => $node->role(),
            'pool_id' => $node->poolId(),
            'issuer_id' => $issuerId,
            // Feed id ikut dicetak karena ia HASH: tanpa ini, mencocokkan apa
            // yang dilihat node dengan apa yang ada di `/feed/inventory` daemon
            // berarti menghitung sha256 dengan tangan.
            'feeds' => [
                'ledger' => $node->ledgerFeedId(),
                'directory' => $node->directoryFeedId(),
                'ledger_label' => WalletTopic::ledgerLabel($node->poolId()),
                'directory_label' => WalletTopic::directoryLabel($node->poolId()),
            ],
            'canonical' => [
                'head_sequence' => $head,
                'blocks' => count($view->blocks),
                'stop_reason' => $view->stopReason,
                'stopped_at_sequence' => $view->stoppedAtSequence,
                'fork_branches' => $view->forkBranches,
            ],
            // Fork yang tersimpan dihitung dari SELURUH block yang didengar,
            // bukan cuma dari titik berhentinya pandangan canonical: bukti
            // equivocation tetap ada walau fork-nya terjadi jauh di depan head.
            'forked_slots' => $node->isReplica() ? ForkChoice::forkedSlots((new ReplicaBlockSource)->heardBlocks($issuerId)) : [],
            'freshness' => [
                'stale' => $stale,
                'last_heard_at' => $node->freshness()->lastHeardAt($node->ledgerFeedId()),
                'window_seconds' => $node->freshness()->windowSeconds(),
            ],
            'quarantine' => QuarantinedEventRecord::query()->count(),
            'accounts' => $accounts,
            'state_root' => $state->accountStateRoot(),
        ], JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES));

        return self::SUCCESS;
    }
}
