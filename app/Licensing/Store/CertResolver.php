<?php

namespace App\Licensing\Store;

use App\Licensing\Cert\OperationalSignerCert;
use App\Licensing\Cert\ReleaseSignerCert;
use App\Licensing\Cert\ResellerCert;
use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\Store\Models\StoredAuthorityEvent;
use InvalidArgumentException;

/**
 * Resolusi cert dari governance forest tersimpan — cert-issue AuthorityEvent
 * membawa payload `{cert_type, cert:{...seluruh field TERMASUK root_signatures}}`,
 * jadi objek Cert bisa direkonstruksi utuh (root_signatures ikut, verifikasi
 * threshold tinggal panggil `Verifier\ChainVerifier::verifyRootSigned()`
 * — tidak ada logic baru, reuse Fase 0).
 *
 * PEMISAHAN JALUR RELEASE. `ReleaseSignerCert` SENGAJA tidak
 * pernah keluar dari `resolve()` — jalur itu dipakai verifier lisensi &
 * katalog (`LicenseIngestPipeline`, `AuthorityIngestPipeline`,
 * `CatalogVerifier`), dan release signer TIDAK boleh bisa menerbitkan
 * lisensi atau menjual offer hanya karena cert-nya kebetulan ada di forest
 * yang sama (40-package-delivery.md "key separation"). Konsumen release
 * memakai `resolveReleaseSigner()` yang eksplisit. `buildFromPayload()`
 * memang mengenal ketiganya karena dipakai ceremony penerbitan cert.
 */
final class CertResolver
{
    public const string TYPE_OPERATIONAL_SIGNER = 'operational-signer';

    public const string TYPE_RESELLER = 'reseller';

    public const string TYPE_RELEASE_SIGNER = 'release-signer';

    public function resolve(string $certId): OperationalSignerCert|ResellerCert|null
    {
        $cert = $this->resolveAny($certId);

        // Fail-closed: release signer tidak pernah sah di jalur lisensi/katalog.
        return $cert instanceof ReleaseSignerCert ? null : $cert;
    }

    public function resolveReleaseSigner(string $certId): ?ReleaseSignerCert
    {
        $cert = $this->resolveAny($certId);

        return $cert instanceof ReleaseSignerCert ? $cert : null;
    }

    private function resolveAny(string $certId): OperationalSignerCert|ResellerCert|ReleaseSignerCert|null
    {
        $row = StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_CERT_ISSUE)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->first(fn (StoredAuthorityEvent $r) => ($r->payload['cert']['cert_id'] ?? null) === $certId);

        if ($row === null) {
            return null;
        }

        return self::buildFromPayload($row->payload['cert_type'] ?? null, $row->payload['cert'] ?? null);
    }

    /**
     * Cek apakah cert sudah di-revoke lewat AuthorityEvent action=cert-revoke
     * (payload `{cert_id}`). Sumber tunggal cek revocation — dipakai
     * `LicenseIngestPipeline` (tolak event baru dari cert revoked) DAN
     * `Catalog\CatalogVerifier` (tolak offer/product dari cert revoked).
     *
     * Cakupan SENGAJA `cert-revoke` per-cert_id saja — `cascade-revoke`
     * (mode `all`, match by product_scope) TIDAK dihitung di sini, konsisten
     * dgn `certIsRevoked()` lama & `RootCeremonyController::activeCerts()`.
     */
    public function isRevoked(string $certId): bool
    {
        return in_array($certId, $this->revokedCertIds(), true);
    }

    /**
     * Semua cert_id yang sudah dicabut — bentuk HIMPUNAN dari `isRevoked()`,
     * dipakai jalur BACA (`Catalog\MarketStore`, `Package\PackageStore`) yang
     * perlu menyaring banyak baris sekaligus tanpa satu query per baris.
     *
     * SENGAJA tanpa cache/memo: container bisa hidup lintas request di Octane,
     * dan daftar revoke yang basi persis kegagalan yang gerbang ini ada untuk
     * mencegah. Biayanya satu query kecil — jumlah event cert-revoke ordo puluhan.
     *
     * @return string[]
     */
    public function revokedCertIds(): array
    {
        return StoredAuthorityEvent::query()
            ->where('action', AuthorityEvent::ACTION_CERT_REVOKE)
            ->where('status', StoredAuthorityEvent::STATUS_VALID)
            ->get()
            ->map(fn (StoredAuthorityEvent $r) => $r->payload['cert_id'] ?? null)
            ->filter(fn (?string $certId) => $certId !== null)
            ->unique()
            ->values()
            ->all();
    }

    public function holderPubkey(OperationalSignerCert|ResellerCert|ReleaseSignerCert $cert): string
    {
        return $cert instanceof ResellerCert ? $cert->resellerPubkey : $cert->holderPubkey;
    }

    /** Kebalikan `buildFromPayload()` — discriminator `cert_type` dari instance cert. */
    public static function certType(OperationalSignerCert|ResellerCert|ReleaseSignerCert $cert): string
    {
        return match (true) {
            $cert instanceof ResellerCert => self::TYPE_RESELLER,
            $cert instanceof ReleaseSignerCert => self::TYPE_RELEASE_SIGNER,
            default => self::TYPE_OPERATIONAL_SIGNER,
        };
    }

    /**
     * Rekonstruksi cert dari payload `{cert_type, cert:{...}}` — static & public
     * supaya bisa dipakai ulang oleh `License\LicenseBundle::fromArray()` (Fase 4)
     * tanpa duplikasi field mapping.
     */
    public static function buildFromPayload(?string $certType, ?array $c): OperationalSignerCert|ResellerCert|ReleaseSignerCert|null
    {
        if ($certType === null || $c === null) {
            return null;
        }

        try {
            return self::instantiate($certType, $c);
        } catch (InvalidArgumentException) {
            // Payload cacat (mis. capability di luar enum) di jalur BACA harus
            // jadi "cert tak dikenal", bukan pengecualian yang menjatuhkan
            // pemanggilnya. Hasilnya tetap fail-closed — verifier memperlakukan
            // null sebagai cert yang tak bisa dipercaya — tapi node yang
            // terlanjur menyimpan cert lama yang cacat tak ikut mati saat
            // membacanya. Penolakan yang berisik ada di sisi PENERBITAN
            // (konstruktor cert), tempat kesalahannya masih bisa diperbaiki.
            return null;
        }
    }

    private static function instantiate(string $certType, array $c): OperationalSignerCert|ResellerCert|ReleaseSignerCert|null
    {
        return match ($certType) {
            self::TYPE_OPERATIONAL_SIGNER => new OperationalSignerCert(
                networkId: $c['network_id'],
                certId: $c['cert_id'],
                holderPubkey: $c['holder_pubkey'],
                capabilities: $c['capabilities'],
                productScope: $c['product_scope'],
                quota: $c['quota'],
                notBefore: $c['not_before'],
                notAfter: $c['not_after'],
                rootEpoch: $c['root_epoch'],
                rootSignatures: $c['root_signatures'],
                schemaVersion: $c['schema_version'],
            ),
            self::TYPE_RESELLER => new ResellerCert(
                networkId: $c['network_id'],
                certId: $c['cert_id'],
                resellerPubkey: $c['reseller_pubkey'],
                displayNameHash: $c['display_name_hash'],
                productScope: $c['product_scope'],
                allowedKinds: $c['allowed_kinds'],
                maxSubscriptionDays: $c['max_subscription_days'],
                baseQuota: $c['base_quota'],
                resellerAgreementHash: $c['reseller_agreement_hash'],
                notBefore: $c['not_before'],
                notAfter: $c['not_after'],
                rootEpoch: $c['root_epoch'],
                rootSignatures: $c['root_signatures'],
                schemaVersion: $c['schema_version'],
            ),
            self::TYPE_RELEASE_SIGNER => new ReleaseSignerCert(
                networkId: $c['network_id'],
                certId: $c['cert_id'],
                holderPubkey: $c['holder_pubkey'],
                productScope: $c['product_scope'],
                notBefore: $c['not_before'],
                notAfter: $c['not_after'],
                rootEpoch: $c['root_epoch'],
                rootSignatures: $c['root_signatures'],
                schemaVersion: $c['schema_version'],
            ),
            default => null,
        };
    }
}
