<?php

namespace App\Wallet\Ledger;

use App\Wallet\Amount\FineMg;
use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Titik konsolidasi state pool (30-asset-chain-schema.md §Materialized state dan
 * checkpoint).
 *
 * Yang paling menentukan di sini bukan angkanya, melainkan **apa yang membuat
 * sebuah checkpoint "final"**: hanya `finality_cert` (quorum M-of-N
 * finality-monitor). `monitor_signature` tunggal tetap korroborasi opsional, dan
 * `external_anchor_ref` **tidak pernah** mereset `at_risk` — ia saksi sejarah,
 * bukan jalur finalitas real-time. Ketiga peran ini gampang bercampur kalau
 * tak dipisahkan tegas, jadi pemisahannya ikut dikodekan di sini supaya tak
 * kembali kabur.
 *
 * **Kenapa `finality_cert` di payload tanpa signature-nya:** tanda tangan quorum
 * monitor dihitung ATAS checkpoint ini. Kalau signature-nya ikut masuk payload,
 * ia menandatangani dirinya sendiri. Jadi payload memuat identitas cert-nya
 * (quorum cert ref, leader, lease, up_to_sequence) — yang memang sudah diketahui
 * issuer saat menyusun block, lihat jalur #17 — sementara signature-nya dibawa
 * di luar payload bersama `issuer_signature`/`monitor_signature`.
 */
final readonly class PoolCheckpoint extends SignedStruct
{
    /**
     * @param  list<string>  $settlementCheckpointRefs
     * @param  null|array{
     *     finality_monitor_quorum_cert_ref: string,
     *     monitor_leader_id: string,
     *     lease_seq: int,
     *     up_to_sequence: int
     * }  $finalityCert
     */
    public function __construct(
        public string $issuerId,
        public string $assetSpecId,
        public int $ledgerEpoch,
        public int $upToSequence,
        public string $blockHash,
        public string $accountStateRoot,
        public FineMg $circulatingSupply,
        public FineMg $locksTotal,
        public string $allocationRefsRoot,
        public string $trustDirectoryCheckpointRef,
        public array $settlementCheckpointRefs,
        public int $createdAt,
        public ?array $finalityCert = null,
        public ?string $externalAnchorRef = null,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_POOL_CHECKPOINT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'issuer_id' => $this->issuerId,
            'asset_spec_id' => $this->assetSpecId,
            'ledger_epoch' => $this->ledgerEpoch,
            'up_to_sequence' => $this->upToSequence,
            'block_hash' => $this->blockHash,
            'account_state_root' => $this->accountStateRoot,
            'circulating_supply_fine_mg' => $this->circulatingSupply->toInt(),
            'locks_total_fine_mg' => $this->locksTotal->toInt(),
            'allocation_refs_root' => $this->allocationRefsRoot,
            'trust_directory_checkpoint_ref' => $this->trustDirectoryCheckpointRef,
            'settlement_checkpoint_refs' => $this->settlementCheckpointRefs,
            'created_at' => $this->createdAt,
            'finality_cert' => $this->finalityCertPayload(),
            'external_anchor_ref' => $this->externalAnchorRef,
        ];
    }

    /**
     * Satu-satunya definisi "final" yang sah. Sengaja TIDAK menerima
     * `monitor_signature` maupun `external_anchor_ref` sebagai pengganti —
     * aturan validasi #14/#17 bergantung padanya, dan melonggarkannya berarti
     * membocorkan invariant `cap ≤ min(bond)` lewat pintu belakang.
     */
    public function isFinal(): bool
    {
        return $this->finalityCert !== null
            && $this->finalityCert['up_to_sequence'] === $this->upToSequence;
    }

    private function finalityCertPayload(): ?array
    {
        if ($this->finalityCert === null) {
            return null;
        }

        return [
            'finality_monitor_quorum_cert_ref' => $this->finalityCert['finality_monitor_quorum_cert_ref'],
            'monitor_leader_id' => $this->finalityCert['monitor_leader_id'],
            'lease_seq' => $this->finalityCert['lease_seq'],
            'up_to_sequence' => $this->finalityCert['up_to_sequence'],
        ];
    }
}
