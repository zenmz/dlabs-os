#![allow(clippy::result_large_err, clippy::needless_borrow)]

pub mod catalog;
pub mod order;
pub mod package;
pub mod routes;

use dlabs_plugin_sdk::prelude::*;

pub fn package() -> Package {
    let mut router = Router::new();
    routes::register_routes(&mut router);

    Package::new().router(router)
}

export_package!(package);
