#![allow(clippy::result_large_err, clippy::needless_borrow)]

//! AiChat Widget Backend - DLabsOS.

pub mod confirmations;
pub mod contact;
pub mod host;
pub mod mcp;
pub mod peer_review;
pub mod recall;
pub mod routes;
pub mod service;
pub mod turns;
pub mod session;
pub mod settings;
pub mod support;

use dlabs_plugin_sdk::prelude::*;

pub fn package() -> Package {
    let mut router = Router::new();
    routes::register_routes(&mut router);

    let package = Package::new()
        .router(router)
        .event(contact::replier::INBOUND_EVENT, contact::replier::handle_inbound)
        .job(contact::replier::REPLY_JOB, contact::replier::run_job)
        .job(contact::agent_query::QUERY_JOB, contact::agent_query::run_job);
    mcp::register(package)
}

export_package!(package);
