#[cfg(not(target_arch = "wasm32"))]
pub mod authority_export;
#[cfg(not(target_arch = "wasm32"))]
pub mod authority_ingest;
#[cfg(not(target_arch = "wasm32"))]
pub mod bundle_importer;
pub mod cert_resolver;
#[cfg(not(target_arch = "wasm32"))]
pub mod cert_store;
#[cfg(not(target_arch = "wasm32"))]
pub mod entitlement_cache_updater;
pub mod ingest_result;
#[cfg(not(target_arch = "wasm32"))]
pub mod license_ingest;
#[cfg(not(target_arch = "wasm32"))]
pub mod license_store;
#[cfg(not(target_arch = "wasm32"))]
pub mod root_policy_store;
pub mod stored_cert;
pub mod wire_codec;

#[cfg(not(target_arch = "wasm32"))]
pub use authority_export::{ImportReport, export_events, import_events};
#[cfg(not(target_arch = "wasm32"))]
pub use authority_ingest::AuthorityIngestPipeline;
#[cfg(not(target_arch = "wasm32"))]
pub use bundle_importer::{BundleImportError, LicenseBundleImporter};
pub use cert_resolver::{
    CertResolver, ResolvedCert, TYPE_OPERATIONAL_SIGNER, TYPE_RELEASE_SIGNER, TYPE_RESELLER,
};
#[cfg(not(target_arch = "wasm32"))]
pub use cert_store::CertStore;
#[cfg(not(target_arch = "wasm32"))]
pub use entitlement_cache_updater::{EntitlementCacheUpdater, EntitlementRecompute};
pub use ingest_result::{IngestOutcome, IngestResult};
#[cfg(not(target_arch = "wasm32"))]
pub use license_ingest::LicenseIngestPipeline;
#[cfg(not(target_arch = "wasm32"))]
pub use license_store::{EntitlementCacheRecord, LicenseStore, LicenseStoreError};
#[cfg(not(target_arch = "wasm32"))]
pub use root_policy_store::{RootPolicyConfig, RootPolicySaveError, RootPolicyStore};
pub use stored_cert::StoredCert;
pub use wire_codec::{DecodedEvent, WireCodec};
