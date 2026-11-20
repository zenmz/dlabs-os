<?php

namespace App\Licensing;

/** Domain-separation tags and canonical object_type values; prevents cross-network and cross-type signature replay. */
final class DomainSeparation
{
    /** Signed bytes are "{TAG}{object_type}\0{canonical_payload_hash}". */
    public const string TAG = "DLABSOS-DMARKET-V1\0";

    /** Commitment tag for private LicensePayload: sha256(TAG || canonical(payload)). */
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

    /** Separate from `package-release` so a core artifact signature cannot be reread as a package release. */
    public const string OBJECT_CORE_RELEASE = 'core-release';

    public const string OBJECT_PACKAGE_WITHDRAWAL = 'package-withdrawal';

    public const string OBJECT_ORDER_REQUEST = 'order-request';

    public const string OBJECT_ORDER_ACCEPTED = 'order-accepted';

    public const string OBJECT_PAYMENT_REPORTED = 'payment-reported';

    public const string OBJECT_ORDER_APPROVED = 'order-approved';

    public const string OBJECT_PRODUCT_DEFINITION = 'product-definition';

    public const string OBJECT_VENDOR_OFFER = 'vendor-offer';

    /** Marketplace listing: self-signed; the object-type vocabulary is shared network-wide. */
    public const string OBJECT_LISTING = 'listing';

    /** Physical-goods fulfillment; a distinct type so signatures cannot be replayed across verticals. */
    public const string OBJECT_LISTING_ORDER_REQUEST = 'listing-order-request';

    public const string OBJECT_LISTING_ORDER_ACCEPTED = 'listing-order-accepted';

    public const string OBJECT_SHIPMENT = 'shipment';

    public const string OBJECT_DELIVERY_CONFIRMATION = 'delivery-confirmation';

    public const string OBJECT_DISPUTE_NOTE = 'dispute-note';

    /** Transaction witness: one payload, two signatures (witness and rated party). */
    public const string OBJECT_TRADE_RECEIPT = 'trade-receipt';

    /** Single schema_version vocabulary; a bump is breaking. */
    public const int SCHEMA_VERSION = 1;
}
