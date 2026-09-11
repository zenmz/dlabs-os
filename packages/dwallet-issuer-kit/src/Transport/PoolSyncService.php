<?php

namespace DLabs\DWalletIssuerKit\Transport;

use App\Wallet\DomainSeparation;
use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Store\BlockHydrator;
use App\Wallet\Store\Models\MembershipRecord;
use App\Wallet\Store\Models\WalletBindingRecord;
use DLabs\DWalletIssuerKit\Store\Models\IssuedBlock;
use DLabs\DWalletIssuerKit\Store\Models\IssuedTransaction;

/**
 * Menerbitkan apa yang belum pernah terbit — idempoten, aman diulang.
 *
 * Kenapa "apa yang belum terbit" jadi konsep tersendiri alih-alih menerbitkan
 * langsung di titik penerbitan: penerbitan menyentuh jaringan, dan jaringan
 * gagal dengan cara yang tak boleh membatalkan penerbitan yang sudah sah
 * (transaksi DB sudah commit, block sudah bernomor). Memisahkannya membuat
 * kegagalan jaringan jadi "belum terbit" — keadaan yang terlihat di kolom
 * `published_at` dan bisa dicoba lagi — alih-alih jadi block yang hilang.
 *
 * Urutan penerbitannya **directory dulu, ledger belakangan**, dan naik menurut
 * `sequence`. Node penerima menolak block yang membernya belum dikenal (#6) dan
 * mengarantina block yang induknya belum tiba; keduanya sembuh sendiri, tapi
 * menerbitkan dengan urutan yang benar membuat jalur normal tidak bergantung
 * pada mekanisme pemulihan.
 */
final class PoolSyncService
{
    public function __construct(
        private readonly PoolPublisher $publisher,
        private readonly string $issuerId,
    ) {}

    /**
     * @param  list<string>  $bootstrapPeers
     * @return array{memberships: int, bindings: int, blocks: int, non_live_blocks: int}
     */
    public function publishPending(array $bootstrapPeers, int $now): array
    {
        $counts = ['memberships' => 0, 'bindings' => 0, 'blocks' => 0, 'non_live_blocks' => 0];

        foreach (MembershipRecord::query()->whereNull('published_at')->orderBy('effective_sequence')->get() as $membership) {
            $this->publisher->publishDirectory(
                DomainSeparation::OBJECT_MEMBERSHIP_CERT,
                $membership->payload,
                $membership->issuer_signature,
                $membership->effective_sequence,
                $bootstrapPeers,
            );

            $membership->update(['published_at' => $now]);
            $counts['memberships']++;
        }

        foreach (WalletBindingRecord::query()->whereNull('published_at')->orderBy('effective_sequence')->get() as $binding) {
            $this->publisher->publishDirectory(
                DomainSeparation::OBJECT_WALLET_BINDING_CERT,
                $binding->payload,
                $binding->issuer_signature,
                (int) $binding->effective_sequence,
                $bootstrapPeers,
            );

            $binding->update(['published_at' => $now]);
            $counts['bindings']++;
        }

        foreach (IssuedBlock::query()->where('issuer_id', $this->issuerId)->whereNull('published_at')->orderBy('sequence')->get() as $row) {
            $transactions = IssuedTransaction::query()
                ->where('block_hash', $row->block_hash)
                ->orderBy('position')
                ->get()
                ->map(fn (IssuedTransaction $tx) => LedgerTransaction::fromPayload($tx->payload))
                ->all();

            $result = $this->publisher->publishBlock(
                BlockHydrator::fromHeader($row->header, $transactions),
                $row->issuer_signature,
                $bootstrapPeers,
            );

            $row->update(['published_at' => $now]);
            $counts['blocks']++;

            if (! $result['rides_live_gossip']) {
                $counts['non_live_blocks']++;
            }
        }

        return $counts;
    }
}
