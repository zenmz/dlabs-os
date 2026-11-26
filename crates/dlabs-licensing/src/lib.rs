//! DLabsOS Licensing Domain Crate (P4.1)
//! Byte-for-byte compatible port of `app/Licensing`.

mod php;
pub mod canonical;
pub mod capability;
pub mod cert;
pub mod domain_separation;
pub mod governance;
pub mod license;
pub mod runtime;
pub mod signed_struct;
pub mod store;
pub mod verifier;

pub use canonical::{Canonical, CanonicalError};
pub use capability::{Capability, ProductScope};
pub use cert::*;
pub use governance::*;
pub use license::*;
pub use runtime::*;
pub use signed_struct::SignedStruct;
pub use store::*;
pub use verifier::*;
