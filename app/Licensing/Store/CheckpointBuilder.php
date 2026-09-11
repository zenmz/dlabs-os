<?php

namespace App\Licensing\Store;

use App\Licensing\Canonical;
use App\Licensing\Store\Models\LicenseCheckpointRecord;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use App\Licensing\Store\Models\StoredIssuerEvent;

/**
 * `LicenseCheckpoint` — optimasi bootstrap/audit, BUKAN consensus root
 * (22-license-replication-and-verification.md). Guard anti-rollback: tolak
 * checkpoint baru kalau ADA head yang turun dari checkpoint tersimpan
 * (G2 #9).
 */
final class CheckpointBuilder
{
    /** @return array{generated_at:int, issuer_heads:array, authority_heads:array, merkle_root_of_events:string} */
    public function snapshot(int $generatedAt): array
    {
        return [
            'generated_at' => $generatedAt,
            'issuer_heads' => $this->issuerHeads(),
            'authority_heads' => $this->authorityHeads(),
            'merkle_root_of_events' => $this->merkleRootOfEvents(),
        ];
    }

    /**
     * Persist checkpoint SIGNED — $signatureHex dihasilkan pemanggil (mis.
     * `KeyVault\UnlockedKey::sign()`), CheckpointBuilder tak tahu-menahu key.
     *
     * @throws RollbackDetectedException
     */
    public function persistSigned(array $snapshot, string $signerCertId, string $signatureHex): LicenseCheckpointRecord
    {
        $latest = LicenseCheckpointRecord::query()->orderByDesc('generated_at')->first();

        if ($latest !== null && $this->isRollback($latest, $snapshot)) {
            throw new RollbackDetectedException('Checkpoint baru punya head lebih rendah dari checkpoint tersimpan.');
        }

        return LicenseCheckpointRecord::create([
            'generated_at' => $snapshot['generated_at'],
            'issuer_heads' => $snapshot['issuer_heads'],
            'authority_heads' => $snapshot['authority_heads'],
            'merkle_root_of_events' => $snapshot['merkle_root_of_events'],
            'signer_cert_id' => $signerCertId,
            'signature' => $signatureHex,
        ]);
    }

    private function issuerHeads(): array
    {
        return StoredIssuerEvent::query()->where('status', StoredIssuerEvent::STATUS_VALID)->get()
            ->groupBy('issuer_pubkey')
            ->map(function ($group) {
                $top = $group->sortByDesc('sequence')->first();

                return ['issuer' => $top->issuer_pubkey, 'sequence' => $top->sequence, 'hash' => $top->event_hash];
            })
            ->values()->all();
    }

    private function authorityHeads(): array
    {
        return StoredAuthorityEvent::query()->where('status', StoredAuthorityEvent::STATUS_VALID)->get()
            ->groupBy('authority_id')
            ->map(function ($group) {
                $top = $group->sortByDesc('authority_sequence')->first();

                return ['authority_id' => $top->authority_id, 'sequence' => $top->authority_sequence, 'hash' => $top->event_hash];
            })
            ->values()->all();
    }

    private function merkleRootOfEvents(): string
    {
        $hashes = StoredIssuerEvent::query()->where('status', StoredIssuerEvent::STATUS_VALID)->pluck('event_hash')
            ->merge(StoredAuthorityEvent::query()->where('status', StoredAuthorityEvent::STATUS_VALID)->pluck('event_hash'))
            ->sort()->values()->all();

        return Canonical::sha256Hex(implode('', $hashes));
    }

    private function isRollback(LicenseCheckpointRecord $latest, array $snapshot): bool
    {
        return $this->hasLowerHead(collect($latest->issuer_heads)->keyBy('issuer'), collect($snapshot['issuer_heads'])->keyBy('issuer'))
            || $this->hasLowerHead(collect($latest->authority_heads)->keyBy('authority_id'), collect($snapshot['authority_heads'])->keyBy('authority_id'));
    }

    private function hasLowerHead($oldByKey, $newByKey): bool
    {
        foreach ($oldByKey as $key => $old) {
            $new = $newByKey->get($key);
            if ($new === null || $new['sequence'] < $old['sequence']) {
                return true;
            }
        }

        return false;
    }
}
