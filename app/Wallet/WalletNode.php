<?php

namespace App\Wallet;

use App\Wallet\Ledger\Validation\NodeValidator;
use App\Wallet\Store\Ingest\DirectoryIngestPipeline;
use App\Wallet\Store\Ingest\LedgerIngestPipeline;
use App\Wallet\Store\IssuedChainSource;
use App\Wallet\Store\LedgerBlockSource;
use App\Wallet\Store\ReplicaBlockSource;
use App\Wallet\Store\StateRebuilder;
use App\Wallet\Store\Views\ConfiguredPolicyView;
use App\Wallet\Store\Views\SqliteTrustDirectoryView;
use App\Wallet\Store\Views\UnreceivedIntentRegistry;
use App\Wallet\Store\Views\UnreceivedReserveView;
use App\Wallet\Transport\FreshnessGate;
use App\Wallet\Transport\WalletTopic;
use RuntimeException;

/**
 * Peran node ini di pool, dirakit dari `config/dwallet.php` — satu tempat,
 * supaya listener, command, dan controller tidak merakitnya sendiri-sendiri
 * dengan pilihan yang sedikit berbeda.
 *
 * Perbedaan yang paling mudah luput kalau dirakit tiga kali: **dari mana state
 * dilipat**. Penerbit melipat chain-nya sendiri (fork mustahil, ditolak DB),
 * replika melipat cabang canonical dari yang ia dengar (fork mungkin, dan
 * jawabannya boleh "tak satu pun final"). Node yang salah merakitnya akan
 * menampilkan angka yang terlihat wajar.
 */
final class WalletNode
{
    public const string ROLE_ISSUER = 'issuer';

    public const string ROLE_REPLICA = 'replica';

    public function poolId(): string
    {
        return (string) config('dwallet.pool_id');
    }

    public function issuerId(): string
    {
        return (string) config('dwallet.issuer_id');
    }

    public function role(): string
    {
        return (string) config('dwallet.role');
    }

    public function isReplica(): bool
    {
        return $this->role() === self::ROLE_REPLICA;
    }

    public function issuerPubkey(): string
    {
        $pubkey = config('dwallet.issuer_pubkey');

        if (! is_string($pubkey) || $pubkey === '') {
            // Gagal keras: node tanpa pubkey issuer tidak bisa memverifikasi
            // apa pun, dan satu-satunya alternatif "terima saja dulu" adalah
            // menerima block dari siapa pun yang mengaku issuer.
            throw new RuntimeException('DWALLET_ISSUER_PUBKEY belum diisi — node tak dapat memverifikasi block pool.');
        }

        return $pubkey;
    }

    public function ledgerFeedId(): string
    {
        return WalletTopic::ledgerFeedId($this->poolId());
    }

    public function directoryFeedId(): string
    {
        return WalletTopic::directoryFeedId($this->poolId());
    }

    public function blockSource(): LedgerBlockSource
    {
        return $this->isReplica() ? new ReplicaBlockSource : new IssuedChainSource;
    }

    public function rebuilder(): StateRebuilder
    {
        return new StateRebuilder($this->blockSource());
    }

    public function directory(): SqliteTrustDirectoryView
    {
        return new SqliteTrustDirectoryView;
    }

    public function validator(): NodeValidator
    {
        return new NodeValidator(
            $this->directory(),
            new UnreceivedIntentRegistry,
            new UnreceivedReserveView,
            new ConfiguredPolicyView((string) config('dwallet.policy_bundle_hash')),
        );
    }

    public function ledgerPipeline(): LedgerIngestPipeline
    {
        return new LedgerIngestPipeline(
            $this->poolId(),
            $this->issuerPubkey(),
            $this->validator(),
            new ReplicaBlockSource,
        );
    }

    public function directoryPipeline(): DirectoryIngestPipeline
    {
        return new DirectoryIngestPipeline(
            $this->poolId(),
            $this->issuerPubkey(),
            config('dwallet.member_id'),
            config('dwallet.member_identity_seed'),
        );
    }

    public function freshness(): FreshnessGate
    {
        return new FreshnessGate((int) config('dwallet.freshness_window_seconds'));
    }
}
