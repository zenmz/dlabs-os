#![allow(clippy::result_large_err)]

use dlabs_plugin_sdk::prelude::*;
use serde_json::Value;

mod env;
mod fold;
mod groups;
mod host;
mod i18n;
mod notify;
#[cfg(test)]
mod testenv;
#[cfg(test)]
mod tests;
mod transfer;
mod validate;

use host::HostEnv;

pub const INBOUND_EVENT: &str = "p2p.inbound";

fn path_param(req: &Request, name: &str) -> String {
    req.path_params.get(name).cloned().unwrap_or_default()
}

/// Upstream routes only match a 64-hex segment; anything else is a 404.
fn hex_param(req: &Request, name: &str) -> Result<String, ApiError> {
    let value = path_param(req, name);
    if validate::is_hex64(&value) {
        Ok(value)
    } else {
        Err(ApiError::not_found("not_found", "Not Found"))
    }
}

fn self_show(_req: Request) -> Result<Response, ApiError> {
    groups::self_show(&HostEnv)
}

fn auto_senders(_req: Request) -> Result<Response, ApiError> {
    groups::auto_senders(&HostEnv)
}

fn allow_auto_sender(req: Request) -> Result<Response, ApiError> {
    groups::allow_auto_sender(&HostEnv, &req.body)
}

fn revoke_auto_sender(req: Request) -> Result<Response, ApiError> {
    groups::revoke_auto_sender(&HostEnv, &hex_param(&req, "endpointId")?)
}

fn list_groups(req: Request) -> Result<Response, ApiError> {
    groups::index(&HostEnv, req.locale())
}

fn upsert_group(req: Request) -> Result<Response, ApiError> {
    let topic = hex_param(&req, "topic")?;
    groups::upsert(&HostEnv, req.locale(), &topic, &req.body)
}

fn destroy_group(req: Request) -> Result<Response, ApiError> {
    let topic = hex_param(&req, "topic")?;
    groups::destroy(&HostEnv, req.locale(), &topic)
}

fn list_packages(_req: Request) -> Result<Response, ApiError> {
    transfer::packages(&HostEnv)
}

fn offer_package(req: Request) -> Result<Response, ApiError> {
    Ok(transfer::offer_http(&HostEnv, req.locale(), &req.body))
}

fn list_jobs(req: Request) -> Result<Response, ApiError> {
    transfer::jobs(&HostEnv, &req.query_params())
}

fn show_job(req: Request) -> Result<Response, ApiError> {
    transfer::job_show(&HostEnv, req.locale(), &path_param(&req, "jobId"))
}

fn accept_job(req: Request) -> Result<Response, ApiError> {
    transfer::accept_http(&HostEnv, req.locale(), &path_param(&req, "jobId"))
}

fn decline_job(req: Request) -> Result<Response, ApiError> {
    transfer::decline_http(&HostEnv, req.locale(), &path_param(&req, "jobId"), &req.body)
}

/// One inbound mailbox frame through every listener (package transfer, group copy, 1:1 fold), as upstream registers them.
pub fn on_inbound(env: &dyn env::Env, payload: &str) {
    // A malformed frame never becomes valid, so it is dropped rather than replayed.
    let Ok(frame) = serde_json::from_str::<Value>(payload) else { return };
    transfer::on_frame(env, &frame);
    groups::fold_group_message(env, &frame);
    fold::handle(env, &frame);
    notify::signal(env, &frame);
}

fn job_id_of(payload: &str) -> String {
    serde_json::from_str::<Value>(payload)
        .ok()
        .and_then(|v| v.get("job_id").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default()
}

pub fn package() -> Package {
    let mut router = Router::new();

    router.get("/self", self_show);
    router.get("/auto-senders", auto_senders);
    router.post("/auto-senders", allow_auto_sender);
    router.delete("/auto-senders/:endpointId", revoke_auto_sender);

    router.get("/groups", list_groups);
    router.put("/groups/:topic", upsert_group);
    router.delete("/groups/:topic", destroy_group);

    router.get("/packages", list_packages);
    router.post("/offers", offer_package);
    router.get("/jobs", list_jobs);
    router.get("/jobs/:jobId", show_job);
    router.post("/jobs/:jobId/accept", accept_job);
    router.post("/jobs/:jobId/decline", decline_job);

    Package::new()
        .router(router)
        .event(INBOUND_EVENT, |payload| {
            on_inbound(&HostEnv, payload);
            Ok(())
        })
        .job(transfer::INSTALL_JOB, |payload| {
            transfer::install_pushed(&HostEnv, &job_id_of(payload)).map(|_| String::new())
        })
        .job(transfer::DELIVER_JOB, |payload| {
            transfer::deliver_accepted(&HostEnv, &job_id_of(payload)).map(|_| String::new())
        })
        .extension("pinned-blobs", "list", |_| {
            let blobs = transfer::in_flight_pins(&HostEnv)?;
            Ok(serde_json::json!({ "blobs": blobs }).to_string())
        })
}

export_package!(package);
