use crate::capabilities::bindings::dlabsos::plugin::{core, licensing, p2p, packages};
use crate::state::PluginCtx;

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
