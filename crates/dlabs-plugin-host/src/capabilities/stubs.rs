use crate::capabilities::bindings::dlabsos::plugin::{
    bus, core, http_client, licensing, p2p, packages, process, realtime,
};
use crate::state::PluginCtx;

impl process::Host for PluginCtx {
    async fn run(
        &mut self,
        _program: String,
        _args: Vec<String>,
        _cwd: Option<String>,
    ) -> Result<process::ProcessOutput, String> {
        Err("permission-denied: process".to_string())
    }
}

impl http_client::Host for PluginCtx {
    async fn send(
        &mut self,
        _method: String,
        _url: String,
        _headers: Vec<(String, String)>,
        _body: Option<Vec<u8>>,
    ) -> Result<http_client::HttpResponse, String> {
        Err("permission-denied: http-client".to_string())
    }
}

impl p2p::Host for PluginCtx {
    async fn mailbox_send(
        &mut self,
        _recipient: String,
        _kind: String,
        _payload: Vec<u8>,
    ) -> Result<(), String> {
        Err("permission-denied: p2p".to_string())
    }

    async fn doc_get(&mut self, _doc_id: String) -> Option<Vec<u8>> {
        None
    }

    async fn blob_get(&mut self, _hash: String) -> Option<Vec<u8>> {
        None
    }

    async fn identity(&mut self) -> String {
        String::new()
    }
}

impl realtime::Host for PluginCtx {
    async fn publish(
        &mut self,
        _channel: String,
        _event: String,
        _payload_json: String,
    ) -> Result<(), String> {
        Err("permission-denied: realtime".to_string())
    }
}

impl bus::Host for PluginCtx {
    async fn publish(&mut self, _event: String, _payload_json: String) -> Result<(), String> {
        Err("permission-denied: bus".to_string())
    }

    async fn enqueue(
        &mut self,
        _job: String,
        _payload_json: String,
        _delay_seconds: Option<u64>,
    ) -> Result<String, String> {
        Err("permission-denied: bus".to_string())
    }
}

impl licensing::Host for PluginCtx {
    async fn get_status(&mut self, _package_slug: String) -> licensing::LicenseStatus {
        licensing::LicenseStatus {
            valid: false,
            tier: "free".to_string(),
            expires_at: None,
        }
    }

    async fn verify_signature(
        &mut self,
        _data: Vec<u8>,
        _signature: Vec<u8>,
        _public_key: String,
    ) -> bool {
        false
    }
}

impl core::Host for PluginCtx {
    async fn get_projects(&mut self) -> Vec<core::ProjectInfo> {
        Vec::new()
    }

    async fn get_task(&mut self, _task_id: String) -> Option<core::TaskInfo> {
        None
    }

    async fn update_task(&mut self, _task_id: String, _status: String) -> Result<(), String> {
        Err("permission-denied: core".to_string())
    }
}

impl packages::Host for PluginCtx {
    async fn call(
        &mut self,
        _target_package: String,
        _point: String,
        _method: String,
        _input_json: String,
    ) -> Result<String, String> {
        Err("permission-denied: packages".to_string())
    }
}
