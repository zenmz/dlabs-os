//! Domain-separation tags and canonical object_type values matching `App\Licensing\DomainSeparation`.

pub const TAG: &str = "DLABSOS-DMARKET-V1\0";
pub const LICENSE_PAYLOAD_TAG: &str = "DLABSOS-LICENSE-PAYLOAD-V1\0";

pub const NETWORK_ID: &str = "dlabsos-production-v1";

pub const OBJECT_ROOT_POLICY: &str = "root-policy";
pub const OBJECT_ROOT_ROTATION: &str = "root-rotation";
pub const OBJECT_OPERATIONAL_SIGNER_CERT: &str = "operational-signer-cert";
pub const OBJECT_RESELLER_CERT: &str = "reseller-cert";
pub const OBJECT_RELEASE_SIGNER_CERT: &str = "release-signer-cert";
pub const OBJECT_SIGNER_ENDPOINT_BINDING: &str = "signer-endpoint-binding";
pub const OBJECT_AUTHORITY_EVENT: &str = "authority-event";
pub const OBJECT_QUOTA_TOPUP: &str = "quota-topup";
pub const OBJECT_CASCADE_REVOKE: &str = "cascade-revoke";
pub const OBJECT_LICENSE_EVENT: &str = "license-event";
pub const OBJECT_PACKAGE_RELEASE: &str = "package-release";
pub const OBJECT_CORE_RELEASE: &str = "core-release";
pub const OBJECT_PACKAGE_WITHDRAWAL: &str = "package-withdrawal";
pub const OBJECT_ORDER_REQUEST: &str = "order-request";
pub const OBJECT_ORDER_ACCEPTED: &str = "order-accepted";
pub const OBJECT_PAYMENT_REPORTED: &str = "payment-reported";
pub const OBJECT_ORDER_APPROVED: &str = "order-approved";
pub const OBJECT_PRODUCT_DEFINITION: &str = "product-definition";
pub const OBJECT_VENDOR_OFFER: &str = "vendor-offer";
/// A store's self-signed identity; `store` key only, never the node endpoint key.
pub const OBJECT_STORE_PROFILE: &str = "store-profile";
/// A review acknowledgement signed by whoever reviewed a submission.
pub const OBJECT_REVIEW_ENDORSEMENT: &str = "review-endorsement";
/// A real-buyer rating bound to a license id; only its holder can sign one.
pub const OBJECT_BUYER_RATING: &str = "buyer-rating";
/// A signed request to move one license to a new device.
pub const OBJECT_MIGRATION_REQUEST: &str = "migration-request";
pub const OBJECT_LISTING: &str = "listing";
pub const OBJECT_LISTING_ORDER_REQUEST: &str = "listing-order-request";
pub const OBJECT_LISTING_ORDER_ACCEPTED: &str = "listing-order-accepted";
pub const OBJECT_SHIPMENT: &str = "shipment";
pub const OBJECT_DELIVERY_CONFIRMATION: &str = "delivery-confirmation";
pub const OBJECT_DISPUTE_NOTE: &str = "dispute-note";
pub const OBJECT_TRADE_RECEIPT: &str = "trade-receipt";

pub const SCHEMA_VERSION: u32 = 1;
