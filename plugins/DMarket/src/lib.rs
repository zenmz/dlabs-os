#![allow(clippy::result_large_err)]

pub mod catalog;
pub mod db;
pub mod delivery;
pub mod host;
pub mod inbound;
pub mod issuance;
pub mod migration;
pub mod order;
pub mod org;
pub mod package;
pub mod blobs;
pub mod discovery;
pub mod publish;
pub mod reseller;
pub mod routes;
pub mod seeder;
pub mod store;
pub mod telemetry;
pub mod submission;
pub mod storefront;
pub mod trust;
pub mod wire;

use dlabs_plugin_sdk::prelude::*;

pub fn package() -> Package {
    let mut router = Router::new();
    routes::register_routes(&mut router);

    // catalog and releases arrive via the feed, orders and bundles via mailbox, all as `p2p.inbound`
    Package::new()
        .router(router)
        .event("p2p.inbound", inbound::on_p2p_inbound)
        .job(inbound::FETCH_ARTIFACT_JOB, inbound::run_fetch_artifact_job)
        .job(blobs::PULL_JOB, |payload| blobs::run_pull(&payload))
        .job(discovery::CATCH_UP_JOB, |payload| discovery::run_catch_up(&payload))
        .extension("pinned-blobs", "list", |_params| delivery::pinned_blobs_json())
        .extension("p2p-feeds", "list", |_params| {
            Ok(serde_json::json!({
                "feeds": [{
                    "app": catalog::CATALOG_APP,
                    "feed_id": catalog::catalog_feed_id(dlabs_licensing::domain_separation::NETWORK_ID),
                }]
            })
            .to_string())
        })
}

export_package!(package);
