#![allow(clippy::result_large_err, clippy::needless_borrow)]

//! AiChat Widget Backend - DLabsOS.

pub mod confirmations;
pub mod peer_review;
pub mod recall;
pub mod routes;
pub mod session;
pub mod settings;

use dlabs_plugin_sdk::prelude::*;

pub fn package() -> Package {
    let mut router = Router::new();
    routes::register_routes(&mut router);

    Package::new().router(router)
}

export_package!(package);
