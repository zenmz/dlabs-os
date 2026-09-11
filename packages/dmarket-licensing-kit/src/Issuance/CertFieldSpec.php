<?php

namespace DLabs\DMarketLicensingKit\Issuance;

use App\Licensing\Capability;
use App\Licensing\License\LicensePayload;
use App\Licensing\Store\CertResolver;
use Illuminate\Validation\Rule;
use InvalidArgumentException;

/**
 * Rumah TUNGGAL aturan validasi + pembentukan field cert per cert_type.
 *
 * Sebelumnya percabangan ini hidup di `RootKeyRegistrationController::store()`
 * (plugin `DMarketKeyRegistration`, sudah dihapus) — satu-satunya tempat
 * yang tahu bahwa reseller butuh `allowed_kinds`/`base_quota` sementara
 * release-signer tak butuh apa-apa. `CertIssuanceCeremony::issue()` sendiri
 * SENGAJA tak memvalidasi tipe apa pun: ia menerima bag asosiatif dan
 * meneruskannya apa adanya ke `CertResolver::buildFromPayload()`. Tanpa kelas
 * ini, menghapus controller itu berarti membuang seluruh validasinya.
 *
 * Kopling ke `App\Licensing\*` di sini konsisten dengan tetangganya
 * (`CertIssuanceCeremony` sudah meng-use `CertResolver`, `DomainSeparation`,
 * `Canonical`): `app/Licensing` adalah core verifikasi yang selalu ada, kit
 * adalah sisi penerbit yang bisa dicabut.
 */
final class CertFieldSpec
{
    public const array TYPES = [
        CertResolver::TYPE_OPERATIONAL_SIGNER,
        CertResolver::TYPE_RESELLER,
        CertResolver::TYPE_RELEASE_SIGNER,
    ];

    /** Kind lisensi yang boleh didelegasikan ke reseller — subset yang dikenal `LicensePayload`. */
    public const array LICENSE_KINDS = [
        LicensePayload::KIND_LIFETIME,
        LicensePayload::KIND_SUBSCRIPTION,
    ];

    /** @return array<int, mixed> */
    public static function certTypeRule(): array
    {
        return ['required', 'string', Rule::in(self::TYPES)];
    }

    /** Field yang dimiliki SEMUA cert type, apa pun tipenya. */
    public static function commonRules(): array
    {
        return [
            'cert_id' => 'required|string|max:64',
            'not_before' => 'required|integer',
            'not_after' => 'required|integer|gt:not_before',
            'product_scope' => 'required|array|min:1',
            'product_scope.*' => 'string',
        ];
    }

    /** Field yang HANYA dimiliki tipe tertentu. */
    public static function rules(string $certType): array
    {
        return match ($certType) {
            CertResolver::TYPE_OPERATIONAL_SIGNER => [
                // Enum tertutup, bukan sekadar string: verifier fail-closed menolak
                // nilai tak dikenal, jadi capability ngawur lolos ceremony sampai
                // cert ikut ditandatangani root dan baru ketahuan jauh kemudian
                // sebagai "cert tidak punya capability catalog.publish".
                'capabilities' => 'required|array|min:1',
                'capabilities.*' => ['string', Rule::enum(Capability::class)],
                'quota' => 'nullable|integer|min:0',
            ],
            CertResolver::TYPE_RESELLER => [
                'allowed_kinds' => 'required|array|min:1',
                'allowed_kinds.*' => ['string', Rule::in(self::LICENSE_KINDS)],
                'max_subscription_days' => 'nullable|integer|min:1',
                'base_quota' => 'required|integer|min:0',
                'reseller_agreement_hash' => 'required|string',
                'display_name_hash' => 'nullable|string',
            ],
            // Tak ada field tambahan: capability `package.release` implisit di
            // payload ReleaseSignerCert, dan release signer tak mengenal quota.
            CertResolver::TYPE_RELEASE_SIGNER => [],
            default => throw new InvalidArgumentException("cert_type \"{$certType}\" tidak dikenal."),
        };
    }

    /**
     * Bag field spesifik tipe, siap di-spread ke `CertIssuanceCeremony::issue()`.
     *
     * WAJIB selalu mengeluarkan SELURUH key milik tipe itu — termasuk yang
     * bernilai null — karena `CertResolver::instantiate()` mengindeks langsung
     * `$c['quota']`, `$c['display_name_hash']`, `$c['max_subscription_days']`
     * tanpa `??`. Key yang hilang = "Undefined array key", bukan default null.
     */
    public static function build(string $certType, array $validated): array
    {
        return match ($certType) {
            CertResolver::TYPE_OPERATIONAL_SIGNER => [
                'capabilities' => $validated['capabilities'],
                'quota' => $validated['quota'] ?? null,
            ],
            CertResolver::TYPE_RESELLER => [
                'display_name_hash' => $validated['display_name_hash'] ?? null,
                'allowed_kinds' => $validated['allowed_kinds'],
                'max_subscription_days' => $validated['max_subscription_days'] ?? null,
                'base_quota' => $validated['base_quota'],
                'reseller_agreement_hash' => $validated['reseller_agreement_hash'],
            ],
            CertResolver::TYPE_RELEASE_SIGNER => [],
            default => throw new InvalidArgumentException("cert_type \"{$certType}\" tidak dikenal."),
        };
    }
}
