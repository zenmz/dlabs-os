pub mod decision;
pub mod freshness;
#[cfg(not(target_arch = "wasm32"))]
pub mod gate_readiness;
pub mod license_service;
pub mod trial;

pub use decision::LicenseDecision;
pub use freshness::LicenseFreshness;
pub use license_service::LicenseService;
pub use trial::{TrialEvaluation, TrialRecord, TrialService, TrialState};
#[cfg(not(target_arch = "wasm32"))]
pub use gate_readiness::{CORE_PRODUCT_ID, GateReadiness, GateSnapshot, GateSurfaces};
