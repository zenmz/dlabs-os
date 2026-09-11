<?php

namespace App\Licensing\Store;

use App\Events\EntitlementChanged;
use App\Licensing\License\LicenseFold;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\Models\EntitlementCacheRecord;
use App\Licensing\Store\Models\StoredIssuerEvent;
use Illuminate\Support\Collection;

/**
 * Materialized `LicenseFold::fold()` (Fase 0) — dipanggil ulang tiap kali
 * event valid baru masuk yang relevan ke suatu license_id.
 *
 * `LicensePayload` itu PRIVAT (tidak lewat feed publik sama sekali, lihat
 * 20-license-chain.md), jadi updater ini menerima $payloadsByCommitment
 * eksplisit dari pemanggil — ia tak punya jalan mengambil payload sendiri.
 *
 * Yang TIDAK butuh payload: pencabutan. Event publiknya membawa
 * `replaces_commitment` yang menunjuk commitment payload yang memang dipegang
 * node ini, jadi rantai publik bisa disusuri sampai menyentuh sesuatu yang
 * dikenali. Penyusuran itu dilakukan di sini supaya `LicenseFold` tetap
 * menerima satu rantai utuh, bukan supaya ia menebak apa yang hilang.
 */
final class EntitlementCacheUpdater
{
    /** @param array<string, LicensePayload> $payloadsByCommitment keyed by LicensePayload::commitment() */
    public function recompute(string $licenseId, array $payloadsByCommitment, int $now): EntitlementCacheRecord
    {
        $rows = StoredIssuerEvent::query()
            ->where('status', StoredIssuerEvent::STATUS_VALID)
            ->get();

        $reachable = self::chainClosure($rows, array_keys($payloadsByCommitment));

        $chain = $rows
            ->filter(fn (StoredIssuerEvent $row) => isset($reachable[$row->license_commitment]))
            ->map(fn (StoredIssuerEvent $row) => [
                'event' => $row->toIssuerEvent(),
                'payload' => $payloadsByCommitment[$row->license_commitment] ?? null,
            ])
            ->values()->all();

        $entitlement = LicenseFold::fold($chain, $now);

        $sebelumnya = EntitlementCacheRecord::query()->find($licenseId);

        $record = EntitlementCacheRecord::updateOrCreate(
            ['license_id' => $licenseId],
            [
                'product_id' => $entitlement->productId,
                'node_pubkey' => $entitlement->nodePubkey,
                'kind' => $entitlement->kind,
                'state' => $entitlement->state->value,
                'effective_expiry' => $entitlement->effectiveExpiry,
                'reason_code' => $entitlement->reasonCode,
            ],
        );

        // Hanya kabarkan kalau keadaannya benar-benar bergerak. Recompute
        // dijalankan ulang untuk tiap event yang masuk; memancarkan tanpa syarat
        // berarti membanjiri browser dengan kabar "tak ada yang berubah".
        $berubah = $sebelumnya === null
            || $sebelumnya->state !== $record->state
            || $sebelumnya->effective_expiry !== $record->effective_expiry
            || $sebelumnya->reason_code !== $record->reason_code;

        if ($berubah) {
            EntitlementChanged::dispatch($record->product_id ?? '', $licenseId, $record->state);
        }

        return $record;
    }

    /**
     * Commitment yang tersambung ke lisensi ini lewat rantai publik — titik
     * awalnya commitment payload yang dipegang, lalu maju ke tiap event yang
     * `replaces_commitment`-nya sudah terjangkau. Commitment ber-salt acak,
     * jadi rantai lisensi lain tak pernah ikut tersapu.
     *
     * @param  Collection<int, StoredIssuerEvent>  $rows
     * @param  string[]  $roots
     * @return array<string, true>
     */
    private static function chainClosure($rows, array $roots): array
    {
        $reachable = array_fill_keys($roots, true);

        do {
            $grew = false;

            foreach ($rows as $row) {
                if ($row->replaces_commitment === null || isset($reachable[$row->license_commitment])) {
                    continue;
                }

                if (isset($reachable[$row->replaces_commitment])) {
                    $reachable[$row->license_commitment] = true;
                    $grew = true;
                }
            }
        } while ($grew);

        return $reachable;
    }
}
