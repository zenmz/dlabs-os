//! Parity contract test runner for DLabsOS: YAML cases, matchers, target runner, and route coverage.

#![allow(clippy::print_stdout)]

pub mod case;
pub mod coverage;
pub mod error;
pub mod matcher;
pub mod recorder;
pub mod runner;

pub use case::{BroadcastAssertion, CaseExpect, CaseRequest, ContractCase, DbAssertion};
pub use coverage::{CoverageReport, generate_coverage_report};
pub use error::ContractError;
pub use matcher::match_json;
pub use recorder::{RecordedExchange, record_exchange};
pub use runner::{RunReport, Target, run_cases};
