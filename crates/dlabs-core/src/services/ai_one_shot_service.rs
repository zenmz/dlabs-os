use std::sync::Arc;

use super::ai_config_service::AiConfigService;

#[derive(Debug, Clone)]
pub struct AiOneShotService {
    config: Arc<AiConfigService>,
}

impl AiOneShotService {
    pub fn new(config: Arc<AiConfigService>) -> Self {
        Self { config }
    }

    pub async fn prompt(&self, text: &str, model: Option<&str>) -> Option<String> {
        let conf = self.config.get();
        let enabled = conf.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
        if !enabled {
            return None;
        }

        let provider = conf
            .get("default_provider")
            .and_then(|v| v.as_str())
            .unwrap_or("claude");

        let default_model = conf
            .get("providers")
            .and_then(|p| p.get(provider))
            .and_then(|m| m.get("default_model"))
            .and_then(|v| v.as_str())
            .unwrap_or("default");

        let selected_model = model.unwrap_or(default_model);

        // Simulation / placeholder for in-process execution or aichatd transport call
        Some(format!(
            "[AI One-Shot Response via {provider} ({selected_model})]: Summary of \"{text}\""
        ))
    }
}
