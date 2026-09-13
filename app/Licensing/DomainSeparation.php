<?php

namespace App\Licensing;

/**
 * Domain-separation tags & object_type kanonik. WAJIB dipakai oleh setiap
 * struct signed di app/Licensing — mencegah replay lintas network/object
 * type (lihat docs/00-reference/60-licensing/40-invariants.md
 * dan 15-threat-model.md).
 */
final class DomainSeparation
{
    /**
     * Tag domain umum untuk semua signed object (cert, event governance,
     * event lisensi, package release, dst). Byte yang ditandatangani WAJIB
     * "{TAG}{object_type}\0{canonical_payload_hash}".
     */
    public const string TAG = "DLABSOS-DMARKET-V1\0";

    /**
     * Tag khusus commitment LicensePayload privat (BUKAN signature, cuma
     * hash komitmen): license_commitment = sha256(TAG || canonical(payload)).
     * Lihat 20-license-chain.md.
     */
    public const string LICENSE_PAYLOAD_TAG = "DLABSOS-LICENSE-PAYLOAD-V1\0";

    public const string NETWORK_ID = 'dlabsos-production-v1';

    public const string OBJECT_ROOT_POLICY = 'root-policy';

    public const string OBJECT_ROOT_ROTATION = 'root-rotation';

    public const string OBJECT_OPERATIONAL_SIGNER_CERT = 'operational-signer-cert';

    public const string OBJECT_RESELLER_CERT = 'reseller-cert';

    public const string OBJECT_RELEASE_SIGNER_CERT = 'release-signer-cert';

    public const string OBJECT_SIGNER_ENDPOINT_BINDING = 'signer-endpoint-binding';

    public const string OBJECT_AUTHORITY_EVENT = 'authority-event';

    public const string OBJECT_QUOTA_TOPUP = 'quota-topup';

    public const string OBJECT_CASCADE_REVOKE = 'cascade-revoke';

    public const string OBJECT_LICENSE_EVENT = 'license-event';

    public const string OBJECT_PACKAGE_RELEASE = 'package-release';

    /**
     * Artefak rilis CORE (`core:bundle`) — objek tersendiri, bukan `package-release`.
     * Keduanya ditandatangani release-signer yang sama, jadi tanpa `object_type` yang
     * berbeda sebuah tanda tangan artefak core bisa dibaca ulang sebagai rilis paket.
     */
    public const string OBJECT_CORE_RELEASE = 'core-release';

    public const string OBJECT_PACKAGE_WITHDRAWAL = 'package-withdrawal';

    public const string OBJECT_ORDER_REQUEST = 'order-request';

    public const string OBJECT_ORDER_ACCEPTED = 'order-accepted';

    public const string OBJECT_PAYMENT_REPORTED = 'payment-reported';

    public const string OBJECT_ORDER_APPROVED = 'order-approved';

    public const string OBJECT_PRODUCT_DEFINITION = 'product-definition';

    public const string OBJECT_VENDOR_OFFER = 'vendor-offer';

    /**
     * Vertikal marketplace (barang fisik) — listing self-signed, tak berantai ke
     * root. Tag domainnya tetap di sini karena kosakata object-type memang tunggal
     * untuk seluruh network (mencegah signature satu tipe dipakai ulang sebagai
     * tipe lain), walau struct-nya hidup di paket vertikal barang.
     */
    public const string OBJECT_LISTING = 'listing';

    /**
     * Pemenuhan pesanan barang fisik (M3). Tipenya TERPISAH dari `order-request`/
     * `order-accepted` vertikal lisensi walau perannya sejajar: isinya memang beda
     * (listing vs offer bercert, ongkir vs term lisensi), dan tag domain berbeda
     * memastikan signature satu vertikal tak pernah bisa dipakai ulang di vertikal
     * lain.
     */
    public const string OBJECT_LISTING_ORDER_REQUEST = 'listing-order-request';

    public const string OBJECT_LISTING_ORDER_ACCEPTED = 'listing-order-accepted';

    public const string OBJECT_SHIPMENT = 'shipment';

    public const string OBJECT_DELIVERY_CONFIRMATION = 'delivery-confirmation';

    public const string OBJECT_DISPUTE_NOTE = 'dispute-note';

    /**
     * Kesaksian transaksi (M4). Satu payload, DUA tanda tangan (penyaksi & pihak
     * yang dinilai) — keduanya memakai tag domain ini, jadi tanda tangan receipt tak
     * bisa dipakai ulang sebagai persetujuan objek jenis lain.
     */
    public const string OBJECT_TRADE_RECEIPT = 'trade-receipt';

    /** Kosakata schema_version tunggal Fase 0 — kenaikan versi = breaking. */
    public const int SCHEMA_VERSION = 1;
}
