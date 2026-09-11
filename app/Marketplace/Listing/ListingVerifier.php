<?php

namespace App\Marketplace\Listing;

use App\Commerce\VerifyResult;
use App\Licensing\DomainSeparation;

/**
 * Verifikasi `Listing` — pure & fail-closed.
 *
 * Sengaja JAUH lebih pendek dari `CatalogVerifier`: tak ada cert yang di-resolve,
 * tak ada revocation, tak ada root policy, tak ada scope produk. Itu bukan
 * kelalaian melainkan konsekuensi langsung keputusan permissionless — tak ada
 * otoritas yang bisa mengesahkan sapu (02-ecosystem-concept.md §2).
 *
 * Yang dibuktikan di sini cuma dua hal: objeknya utuh & masuk akal, dan penerbitnya
 * benar-benar pemegang `seller_signer_pubkey`. Kepercayaan pada penjualnya urusan
 * reputasi (38-reputation-and-trust-graph.md), bukan urusan verifier.
 */
final class ListingVerifier
{
    private const array KNOWN_STATUS = [Listing::STATUS_ACTIVE, Listing::STATUS_RETIRED];

    private const array KNOWN_STOCK = [Listing::STOCK_AVAILABLE, Listing::STOCK_LIMITED, Listing::STOCK_OUT];

    public function verify(Listing $listing): VerifyResult
    {
        if ($listing->networkId !== DomainSeparation::NETWORK_ID) {
            return VerifyResult::invalid('network_id tidak dikenal.');
        }

        if ($listing->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return VerifyResult::invalid('schema_version tidak dikenal.');
        }

        if (! in_array($listing->status, self::KNOWN_STATUS, true)) {
            return VerifyResult::invalid('status tidak dikenal: '.$listing->status);
        }

        if (! in_array($listing->stockHint, self::KNOWN_STOCK, true)) {
            return VerifyResult::invalid('stock_hint tidak dikenal: '.$listing->stockHint);
        }

        if (trim($listing->title) === '' || mb_strlen($listing->title) > ListingLimits::MAX_TITLE) {
            return VerifyResult::invalid('title kosong atau melebihi '.ListingLimits::MAX_TITLE.' karakter.');
        }

        if (mb_strlen($listing->description) > ListingLimits::MAX_DESCRIPTION) {
            return VerifyResult::invalid('description melebihi '.ListingLimits::MAX_DESCRIPTION.' karakter.');
        }

        if (mb_strlen($listing->category) > ListingLimits::MAX_CATEGORY) {
            return VerifyResult::invalid('category melebihi '.ListingLimits::MAX_CATEGORY.' karakter.');
        }

        if ($listing->amountMinor < 0) {
            return VerifyResult::invalid('amount_minor tidak boleh negatif.');
        }

        if ($listing->listingVersion < 1) {
            return VerifyResult::invalid('listing_version wajib >= 1.');
        }

        if (count($listing->shippingRegions) > ListingLimits::MAX_SHIPPING_REGIONS) {
            return VerifyResult::invalid('shipping_regions melebihi '.ListingLimits::MAX_SHIPPING_REGIONS.' entri.');
        }

        $media = $this->verifyMedia($listing);
        if (! $media->valid) {
            return $media;
        }

        if (! $this->isHex64($listing->sellerSignerPubkey)) {
            return VerifyResult::invalid('seller_signer_pubkey bukan pubkey hex 64 karakter.');
        }

        if (trim($listing->sellerEndpointId) === '') {
            return VerifyResult::invalid('seller_endpoint_id kosong — tak ada alamat yang bisa dihubungi.');
        }

        // Terakhir & paling menentukan: penerbitnya memang pemegang key itu.
        if (! $listing->signatureValidFor($listing->signature, $listing->sellerSignerPubkey)) {
            return VerifyResult::invalid('Signature tidak valid terhadap seller_signer_pubkey.');
        }

        return VerifyResult::ok();
    }

    /**
     * Media hanya menyimpan HASH; byte-nya ditarik lewat blob P2P dan dicocokkan
     * ke hash ini sebelum ditampilkan. Hash yang bukan sha256 hex berarti tak akan
     * pernah bisa dicocokkan — tolak sekarang daripada menyimpan rujukan mati.
     */
    private function verifyMedia(Listing $listing): VerifyResult
    {
        if (count($listing->media) > ListingLimits::MAX_MEDIA) {
            return VerifyResult::invalid('media melebihi '.ListingLimits::MAX_MEDIA.' entri.');
        }

        foreach ($listing->media as $item) {
            if (! is_array($item) || ! isset($item['blob_sha256'], $item['size'], $item['mime'])) {
                return VerifyResult::invalid('entri media tak lengkap (butuh blob_sha256, size, mime).');
            }

            if (! $this->isHex64((string) $item['blob_sha256'])) {
                return VerifyResult::invalid('media.blob_sha256 bukan sha256 hex 64 karakter.');
            }

            if (! is_int($item['size']) || $item['size'] <= 0) {
                return VerifyResult::invalid('media.size wajib bilangan bulat > 0.');
            }

            if (! str_starts_with((string) $item['mime'], 'image/')) {
                return VerifyResult::invalid('media.mime hanya boleh image/* di v1.');
            }
        }

        return VerifyResult::ok();
    }

    private function isHex64(string $value): bool
    {
        return strlen($value) === 64 && ctype_xdigit($value);
    }
}
