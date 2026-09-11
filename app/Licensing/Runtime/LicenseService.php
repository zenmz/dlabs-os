<?php

namespace App\Licensing\Runtime;

use App\Licensing\License\EntitlementState;
use App\Licensing\Runtime\Trial\TrialService;
use App\Licensing\Runtime\Trial\TrialState;
use App\Licensing\Store\LicenseStore;

/**
 * Mesin keputusan runtime di atas `LicenseStore::entitlementFor()` — bukan
 * verifier baru, murni derivasi `EntitlementCacheRecord` (+ masa coba lokal)
 * jadi `LicenseDecision`. Dipakai `RequireLicense` middleware dan endpoint
 * `GET /api/licenses/decision/{product_id}` yang menyuapi `ctx.license`.
 */
final class LicenseService
{
    public function __construct(
        private readonly LicenseStore $store,
        private readonly TrialService $trials,
    ) {}

    /**
     * Keadaan runtime apa adanya. Membaca masa coba yang SUDAH ada, tapi tak
     * pernah memulainya — memulai trial adalah akibat dari gerbang yang
     * menolak, bukan akibat dari seseorang melihat status.
     */
    public function status(string $productId): LicenseDecision
    {
        return $this->decide($productId, startTrial: false);
    }

    /**
     * Gerbang aksi. `$options['allow_trial']` (default true) menentukan apakah
     * masa coba boleh membuka pintu — dan, kalau produk ini menawarkannya dan
     * belum pernah dicoba, memulainya di sini. Set false untuk aksi yang
     * memang hanya boleh dengan lisensi penuh.
     */
    public function require(string $productId, array $options = []): LicenseDecision
    {
        $allowTrial = $options['allow_trial'] ?? true;

        return $this->decide($productId, startTrial: (bool) $allowTrial, allowTrial: (bool) $allowTrial);
    }

    private function decide(string $productId, bool $startTrial, bool $allowTrial = true): LicenseDecision
    {
        $record = $this->store->entitlementFor($productId);

        // Adanya entitlement — dalam keadaan APA PUN — menutup jalur masa coba.
        //
        // Aktif: trial tak relevan, yang sudah membeli tak boleh ikut kena
        // hitungan mundur. Tidak aktif (expired/revoked/quarantined): trial
        // tak boleh jadi pintu belakang. Tanpa aturan ini, lisensi yang baru
        // saja DICABUT justru menghadiahkan masa coba baru kepada pemiliknya —
        // pencabutan jadi tak ada artinya.
        if ($record !== null) {
            $state = EntitlementState::from($record->state);

            return new LicenseDecision(
                productId: $productId,
                status: $state->value,
                allowed: $state === EntitlementState::Active,
                licenseId: $record->license_id,
                effectiveExpiry: $record->effective_expiry,
                reasonCode: $record->reason_code,
            );
        }

        $trial = $startTrial
            ? $this->trials->startIfEligible($productId)
            : $this->trials->evaluate($productId);

        // Trial yang hidup membuka pintu hanya kalau pemanggil mengizinkannya.
        if ($trial->state === TrialState::Active && $allowTrial) {
            return new LicenseDecision(
                productId: $productId,
                status: TrialState::Active->value,
                allowed: true,
                effectiveExpiry: $trial->expiresAt,
                trial: $trial->toArray(),
            );
        }

        // Tak ada entitlement sama sekali, dan trial tak membuka pintu. Status
        // yang dilaporkan adalah yang paling menjelaskan kenapa: keadaan trial
        // kalau produk ini memang menawarkannya (habis, jam mencurigakan,
        // baris diutak-atik), kalau tidak ya `absent` polos.
        return new LicenseDecision(
            productId: $productId,
            status: $trial->state === TrialState::None ? EntitlementState::Absent->value : $trial->state->value,
            allowed: false,
            trial: $trial->state === TrialState::None ? null : $trial->toArray(),
        );
    }
}
