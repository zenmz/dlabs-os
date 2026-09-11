<?php

namespace App\Wallet\Store;

use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Ledger\PoolBlock;

/**
 * Menghidupkan kembali `PoolBlock` dari header tersimpan.
 *
 * Satu tempat untuk dua sumber (chain sendiri dan replika) karena kalau ada
 * dua, salah satunya akan membaca field dengan cara yang sedikit berbeda —
 * dan "sedikit berbeda" pada objek yang di-hash berarti `block_hash` yang
 * berbeda untuk block yang sama.
 */
final class BlockHydrator
{
    /**
     * @param  array<string, mixed>  $header
     * @param  list<LedgerTransaction>  $transactions
     */
    public static function fromHeader(array $header, array $transactions): PoolBlock
    {
        return new PoolBlock(
            issuerId: $header['issuer_id'],
            assetSpecId: $header['asset_spec_id'],
            ledgerEpoch: $header['ledger_epoch'],
            sequence: $header['sequence'],
            prevBlockHash: $header['prev_block_hash'],
            createdAt: $header['created_at'],
            trustDirectoryCheckpointRef: $header['trust_directory_checkpoint_ref'],
            policyBundleHash: $header['policy_bundle_hash'],
            transactionsRoot: $header['transactions_root'],
            transactions: $transactions,
            schemaVersion: $header['schema_version'],
        );
    }
}
