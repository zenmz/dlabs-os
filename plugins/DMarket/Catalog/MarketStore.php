<?php

namespace App\Plugins\DMarket\Catalog;

use App\Licensing\Store\CertResolver;
use App\Licensing\Store\IngestResult;
use App\Plugins\DMarket\Catalog\Models\StoredProductDefinition;
use App\Plugins\DMarket\Catalog\Models\StoredVendorOffer;

/**
 * Facade query MarketStore — paralel `App\Licensing\Store\LicenseStore`.
 * Semua method publik hanya mengembalikan objek yang SUDAH terverifikasi
 * (`verify_status=valid`); quarantined tak pernah keluar dari sini (dipakai
 * buyer/OrderService utk resolve offer_id → objek terverifikasi, mengganti
 * input sintetis 35-order-protocol.md Fase 6B — lihat OrderService::submit()).
 *
 * FAIL-CLOSED SAAT BACA. Selain `verify_status`, semua query di
 * sini juga membuang baris yang cert-nya sudah dicabut. Sapu-bersih saat
 * `cert-revoke` tiba (`App\Plugins\DMarket\Listeners\PurgeRevokedCertArtifacts`) sudah menghapus
 * barisnya, jadi filter ini lapis kedua: kalau ada jalur revoke yang belum
 * terpikir dan luput dari sapu, gerbang beli/tampil tetap tertutup — bukan
 * terbuka sampai seseorang menyadarinya.
 */
final class MarketStore
{
    public function __construct(
        private readonly CatalogIngestPipeline $pipeline,
        private readonly CertResolver $certResolver,
    ) {}

    /** Versi terbaru ProductDefinition tervalidasi untuk product_id ini, kalau ada. */
    public function verifiedProduct(string $productId): ?ProductDefinition
    {
        $row = StoredProductDefinition::query()
            ->where('product_id', $productId)
            ->where('verify_status', StoredProductDefinition::VERIFY_VALID)
            ->whereNotIn('publisher_cert_id', $this->certResolver->revokedCertIds())
            ->orderByDesc('catalog_version')
            ->first();

        return $row?->toProductDefinition();
    }

    /**
     * @return ProductDefinition[] versi tertinggi tiap product_id yang tervalidasi.
     *
     * Storefront awalnya terkunci ke satu produk (`dlabsos-core`) sehingga
     * `verifiedProduct()` cukup; begitu plugin/widget premium ikut dijual, katalog
     * butuh daftar. Gerbangnya tetap sama: quarantined tak pernah keluar dari sini.
     */
    public function verifiedProducts(): array
    {
        return StoredProductDefinition::query()
            ->where('verify_status', StoredProductDefinition::VERIFY_VALID)
            ->whereNotIn('publisher_cert_id', $this->certResolver->revokedCertIds())
            ->orderBy('product_id')
            ->orderByDesc('catalog_version')
            ->get()
            ->unique('product_id')
            ->map(fn (StoredProductDefinition $row) => $row->toProductDefinition())
            ->values()
            ->all();
    }

    public function verifiedOfferByHash(string $offerHash): ?VendorOffer
    {
        $row = StoredVendorOffer::query()
            ->whereKey($offerHash)
            ->where('verify_status', StoredVendorOffer::VERIFY_VALID)
            ->whereNotIn('seller_cert_id', $this->certResolver->revokedCertIds())
            ->first();

        return $row?->toVendorOffer();
    }

    /** offer_id = human identifier dipilih buyer di UI/CLI (`order:submit`), BEDA dari offer_hash content-addressed. */
    public function verifiedOfferById(string $offerId): ?VendorOffer
    {
        $row = StoredVendorOffer::query()
            ->where('offer_id', $offerId)
            ->where('verify_status', StoredVendorOffer::VERIFY_VALID)
            ->whereNotIn('seller_cert_id', $this->certResolver->revokedCertIds())
            ->first();

        return $row?->toVendorOffer();
    }

    /** @return VendorOffer[] semua offer tervalidasi masih dalam valid_from..valid_until untuk satu product_id. */
    public function offersForProduct(string $productId, int $now): array
    {
        return StoredVendorOffer::query()
            ->where('product_id', $productId)
            ->where('verify_status', StoredVendorOffer::VERIFY_VALID)
            ->whereNotIn('seller_cert_id', $this->certResolver->revokedCertIds())
            ->where('valid_from', '<=', $now)
            ->where('valid_until', '>=', $now)
            ->get()
            ->map(fn (StoredVendorOffer $row) => $row->toVendorOffer())
            ->all();
    }

    /** @return IngestResult[] */
    public function reprocessQuarantine(int $now): array
    {
        return $this->pipeline->reprocessQuarantine($now);
    }

    /** Angka di sini memakai gerbang yang SAMA dengan `verified*()` supaya ringkasan tak pernah mengklaim lebih banyak dari yang bisa dibeli. */
    public function statusSummary(): array
    {
        $revoked = $this->certResolver->revokedCertIds();

        return [
            'products_valid' => StoredProductDefinition::query()->where('verify_status', StoredProductDefinition::VERIFY_VALID)->whereNotIn('publisher_cert_id', $revoked)->count(),
            'products_quarantined' => StoredProductDefinition::query()->where('verify_status', StoredProductDefinition::VERIFY_QUARANTINED)->count(),
            'offers_valid' => StoredVendorOffer::query()->where('verify_status', StoredVendorOffer::VERIFY_VALID)->whereNotIn('seller_cert_id', $revoked)->count(),
            'offers_quarantined' => StoredVendorOffer::query()->where('verify_status', StoredVendorOffer::VERIFY_QUARANTINED)->count(),
        ];
    }
}
