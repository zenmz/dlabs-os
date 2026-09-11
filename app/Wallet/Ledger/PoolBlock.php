<?php

namespace App\Wallet\Ledger;

use App\Wallet\DomainSeparation;
use App\Wallet\Merkle\MerkleTree;
use App\Wallet\SignedStruct;

/**
 * Satu block canonical PoolLedger (30-asset-chain-schema.md §Block).
 *
 * Urutan chain ditentukan **field signed** `issuer_id`/`ledger_epoch`/
 * `sequence`/`prev_block_hash` — bukan oleh urutan datangnya di jaringan, bukan
 * pula oleh LWW/CRDT. Kernel P2P (pipa `feed()`) memang sengaja tidak memilih
 * cabang canonical; ia menyimpan KEDUA cabang saat fork dan menyerahkan
 * fork-choice ke plugin.
 *
 * **Header vs body.** `transactions[]` berada di LUAR payload yang
 * ditandatangani; block berkomitmen pada isinya lewat `transactions_root`
 * (Merkle sungguhan) saja. Kalau transaksi ikut inline di payload yang
 * ditandatangani, itu membatalkan janji `TransactionInclusionProof` di dokumen
 * yang sama: `block_hash` yang dihitung dari payload berisi seluruh transaksi
 * berarti untuk sampai ke `transactions_root`, seorang light-client tetap harus
 * diberi **semua** transaksi — persis yang ingin dihindari, sekaligus
 * membocorkan transaksi orang lain ke pihak yang cuma ingin membuktikan satu
 * transaksinya sendiri.
 * Dengan pemisahan ini, header cukup ~300 byte, bisa diverifikasi sendiri, dan
 * body-nya tetap terjamin karena root mengunci isinya
 * ({@see self::bodyMatchesRoot()}).
 */
final readonly class PoolBlock extends SignedStruct
{
    /** @param  list<LedgerTransaction>  $transactions  BODY — tidak ikut ditandatangani, dikunci `transactions_root` */
    public function __construct(
        public string $issuerId,
        public string $assetSpecId,
        public int $ledgerEpoch,
        public int $sequence,
        public ?string $prevBlockHash,
        public int $createdAt,
        public string $trustDirectoryCheckpointRef,
        public string $policyBundleHash,
        public string $transactionsRoot,
        public array $transactions = [],
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    /**
     * Bentuk block dari transaksinya sendiri — `transactions_root` dihitung, tak
     * bisa salah ketik. Jalur konstruktor biasa tetap ada karena node yang cuma
     * menerima header memang tidak punya body untuk dihitung.
     *
     * @param  list<LedgerTransaction>  $transactions
     */
    public static function of(
        string $issuerId,
        string $assetSpecId,
        int $ledgerEpoch,
        int $sequence,
        ?string $prevBlockHash,
        int $createdAt,
        string $trustDirectoryCheckpointRef,
        string $policyBundleHash,
        array $transactions,
        int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ): self {
        return new self(
            $issuerId,
            $assetSpecId,
            $ledgerEpoch,
            $sequence,
            $prevBlockHash,
            $createdAt,
            $trustDirectoryCheckpointRef,
            $policyBundleHash,
            self::rootOf($transactions),
            $transactions,
            $schemaVersion,
        );
    }

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_POOL_BLOCK;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'issuer_id' => $this->issuerId,
            'asset_spec_id' => $this->assetSpecId,
            'ledger_epoch' => $this->ledgerEpoch,
            'sequence' => $this->sequence,
            // Genesis epoch tidak punya pendahulu — ditulis eksplisit `null`,
            // bukan string kosong, supaya "tidak ada" tak pernah tertukar
            // dengan "ada tapi kosong".
            'prev_block_hash' => $this->prevBlockHash,
            'created_at' => $this->createdAt,
            'trust_directory_checkpoint_ref' => $this->trustDirectoryCheckpointRef,
            'policy_bundle_hash' => $this->policyBundleHash,
            'transactions_root' => $this->transactionsRoot,
        ];
    }

    public function blockHash(): string
    {
        return $this->contentHash();
    }

    public function isGenesis(): bool
    {
        return $this->sequence === 0 && $this->prevBlockHash === null;
    }

    /**
     * Body yang dipegang cocok dengan komitmen di header. Wajib dipanggil
     * SEBELUM body dipakai menghitung state — tanpa itu, pemisahan header/body
     * justru jadi lubang: header sah, isi ditukar.
     */
    public function bodyMatchesRoot(): bool
    {
        return hash_equals($this->transactionsRoot, self::rootOf($this->transactions));
    }

    public function merkleTree(): MerkleTree
    {
        return self::treeOf($this->transactions);
    }

    /** @param  list<LedgerTransaction>  $transactions */
    public static function rootOf(array $transactions): string
    {
        return self::treeOf($transactions)->root();
    }

    /**
     * Daun pohon adalah **encoding kanonik payload transaksi**, bukan `tx_id`-nya.
     * Keduanya setara secara komitmen (tx_id = hash payload), tapi memakai
     * payload membuat verifier inclusion proof tidak perlu mempercayai tx_id
     * yang disodorkan bersama proof — ia menghitungnya sendiri dari isi.
     *
     * @param  list<LedgerTransaction>  $transactions
     */
    private static function treeOf(array $transactions): MerkleTree
    {
        return MerkleTree::ofPayloads(array_map(
            fn (LedgerTransaction $tx) => $tx->payload(),
            $transactions,
        ));
    }
}
