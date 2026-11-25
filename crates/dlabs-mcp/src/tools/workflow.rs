use async_trait::async_trait;
use chrono::Utc;
use serde_json::{json, Value};

use crate::protocol::ToolCallResult;
use crate::tool::{Tool, ToolContext, ToolError, WorkflowArtifact, WorkflowRecord};

/// `workflow.advance`
pub struct WorkflowAdvanceTool;

#[async_trait]
impl Tool for WorkflowAdvanceTool {
    fn name(&self) -> &str {
        "workflow.advance"
    }

    fn description(&self) -> &str {
        "Completes the active workflow step, records artifact output, and advances the workflow to the next role's agent."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "workflow_uuid": {
                    "type": "string",
                    "description": "UUID of the workflow to advance (required)"
                },
                "summary": {
                    "type": "string",
                    "description": "Summary of the current step's results (required)"
                },
                "artifacts": {
                    "type": "array",
                    "description": "List of links, documents, or files produced (optional)"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        true
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let uuid = args
            .get("workflow_uuid")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");
        let summary = args
            .get("summary")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");

        if uuid.is_empty() {
            return Err(ToolError::Validation(
                "Field \"workflow_uuid\" is required.".to_string(),
            ));
        }

        if summary.is_empty() {
            return Err(ToolError::Validation(
                "Field \"summary\" (work result) is required.".to_string(),
            ));
        }

        let mut workflows = ctx.workflows.write().map_err(|_| {
            ToolError::Execution("Failed to acquire workflows lock".to_string())
        })?;

        let wf = match workflows.iter_mut().find(|w| w.uuid == uuid) {
            Some(w) => w,
            None => {
                return Err(ToolError::NotFound(format!(
                    "Workflow with UUID '{uuid}' not found."
                )))
            }
        };

        if wf.status != "active" {
            return Err(ToolError::Validation(format!(
                "Workflow is not active (status: {}).",
                wf.status
            )));
        }

        let step_idx = wf.current_step;
        if step_idx < wf.steps.len() {
            if let Some(step_obj) = wf.steps.get_mut(step_idx).and_then(|v| v.as_object_mut()) {
                step_obj.insert("status".to_string(), json!("completed"));
                step_obj.insert("output_summary".to_string(), json!(summary));
            }
        }

        wf.current_step += 1;
        if wf.current_step >= wf.steps.len() {
            wf.status = "completed".to_string();
        }
        wf.updated_at = Utc::now();

        let updated_record = wf.clone();

        ctx.record_activity(
            "workflow",
            Some(uuid.to_string()),
            "agent",
            "AI Assistant",
            format!("Advanced workflow {uuid} to step {}", wf.current_step),
            "info",
        );

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "workflow_uuid": uuid,
            "status": updated_record.status,
            "current_step": updated_record.current_step,
            "summary": summary
        })))
    }
}

/// `workflow.attach_artifact`
pub struct WorkflowAttachArtifactTool;

#[async_trait]
impl Tool for WorkflowAttachArtifactTool {
    fn name(&self) -> &str {
        "workflow.attach_artifact"
    }

    fn description(&self) -> &str {
        "Saves and attaches an artifact file (.md spec, OpenAPI JSON, git diff patch, or log) to the active workflow."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "workflow_uuid": {
                    "type": "string",
                    "description": "UUID of the workflow to attach the artifact to (required)"
                },
                "name": {
                    "type": "string",
                    "description": "Artifact file name, e.g. \"architecture-spec.md\" or \"patch.diff\" (required)"
                },
                "content": {
                    "type": "string",
                    "description": "File content as text, JSON, Markdown, or diff (required)"
                },
                "mime_type": {
                    "type": "string",
                    "description": "Optional file MIME type, e.g. \"text/markdown\" or \"application/json\""
                },
                "step_id": {
                    "type": "string",
                    "description": "Optional workflow step ID (default: current active step)"
                },
                "task_id": {
                    "type": "integer",
                    "description": "Optional local task ID to link"
                },
                "creator_name": {
                    "type": "string",
                    "description": "Name of the agent that created the artifact (default: \"AI Assistant\")"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        true
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let uuid = args
            .get("workflow_uuid")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");
        let name = args
            .get("name")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");
        let content = args
            .get("content")
            .and_then(|v| v.as_str())
            .unwrap_or("");

        if uuid.is_empty() {
            return Err(ToolError::Validation(
                "Field \"workflow_uuid\" is required.".to_string(),
            ));
        }

        if name.is_empty() {
            return Err(ToolError::Validation(
                "Field \"name\" (file name) is required.".to_string(),
            ));
        }

        if content.is_empty() {
            return Err(ToolError::Validation(
                "Field \"content\" (file content) is required.".to_string(),
            ));
        }

        let mut workflows = ctx.workflows.write().map_err(|_| {
            ToolError::Execution("Failed to acquire workflows lock".to_string())
        })?;

        let wf = match workflows.iter_mut().find(|w| w.uuid == uuid) {
            Some(w) => w,
            None => {
                return Err(ToolError::NotFound(format!(
                    "Workflow with UUID '{uuid}' not found."
                )))
            }
        };

        let mime_type = args
            .get("mime_type")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let step_id = args
            .get("step_id")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let task_id = args.get("task_id").and_then(|v| v.as_i64());
        let creator_name = args
            .get("creator_name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| Some("AI Assistant".to_string()));

        let artifact_uuid = uuid::Uuid::new_v4().to_string();
        let artifact = WorkflowArtifact {
            uuid: artifact_uuid.clone(),
            name: name.to_string(),
            content: content.to_string(),
            mime_type,
            step_id,
            task_id,
            creator_name,
            created_at: Utc::now(),
        };

        wf.artifacts.push(artifact.clone());
        wf.updated_at = Utc::now();

        ctx.record_activity(
            "artifact",
            Some(artifact_uuid.clone()),
            "agent",
            "AI Assistant",
            format!("Attached artifact '{name}' to workflow {uuid}"),
            "info",
        );

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "artifact_uuid": artifact_uuid,
            "name": name,
            "workflow_uuid": uuid
        })))
    }
}

/// `workflow.create`
pub struct WorkflowCreateTool;

#[async_trait]
impl Tool for WorkflowCreateTool {
    fn name(&self) -> &str {
        "workflow.create"
    }

    fn description(&self) -> &str {
        "Creates a new multi-agent workflow with a chained step pipeline (default: architect -> backend -> frontend -> qa)."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "title": {
                    "type": "string",
                    "description": "Title or name of the project/workflow (required)"
                },
                "description": {
                    "type": "string",
                    "description": "Summary of the workflow goal"
                },
                "initial_context": {
                    "type": "object",
                    "description": "Initial workflow context data (e.g. repo name, issue id, reference documents)"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        false
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        true
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let title = args
            .get("title")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");

        if title.is_empty() {
            return Err(ToolError::Validation("Field \"title\" is required.".to_string()));
        }

        let description = args
            .get("description")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let initial_context = args.get("initial_context").cloned();

        let default_steps = vec![
            json!({ "step_id": "step-1", "title": "System Architecture", "role": "architect", "status": "in_progress" }),
            json!({ "step_id": "step-2", "title": "Backend Implementation", "role": "backend", "status": "pending" }),
            json!({ "step_id": "step-3", "title": "Frontend UI", "role": "frontend", "status": "pending" }),
            json!({ "step_id": "step-4", "title": "Quality Assurance", "role": "qa", "status": "pending" }),
        ];

        let mut workflows = ctx.workflows.write().map_err(|_| {
            ToolError::Execution("Failed to acquire workflows lock".to_string())
        })?;

        let wf_uuid = uuid::Uuid::new_v4().to_string();
        let record = WorkflowRecord {
            uuid: wf_uuid.clone(),
            title: title.to_string(),
            description,
            status: "active".to_string(),
            current_step: 0,
            steps: default_steps,
            artifacts: Vec::new(),
            initial_context,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        workflows.push(record.clone());

        ctx.record_activity(
            "workflow",
            Some(wf_uuid.clone()),
            "agent",
            "AI Assistant",
            format!("Created workflow '{title}' ({wf_uuid})"),
            "info",
        );

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "workflow": record
        })))
    }
}

/// `workflow.get_artifact`
pub struct WorkflowGetArtifactTool;

#[async_trait]
impl Tool for WorkflowGetArtifactTool {
    fn name(&self) -> &str {
        "workflow.get_artifact"
    }

    fn description(&self) -> &str {
        "Reads the content and metadata of an artifact file (.md spec, OpenAPI schema, diff patch, or log) attached by a previous agent."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "artifact_uuid": {
                    "type": "string",
                    "description": "UUID or SHA-256 hash of the artifact file to read (required)"
                },
                "max_chars": {
                    "type": "integer",
                    "description": "Maximum number of content characters returned (default: 20000)"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let artifact_uuid = args
            .get("artifact_uuid")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");

        if artifact_uuid.is_empty() {
            return Err(ToolError::Validation(
                "Field \"artifact_uuid\" is required.".to_string(),
            ));
        }

        let max_chars = args
            .get("max_chars")
            .and_then(|v| v.as_i64())
            .unwrap_or(20000)
            .max(100) as usize;

        let workflows = ctx.workflows.read().map_err(|_| {
            ToolError::Execution("Failed to acquire workflows lock".to_string())
        })?;

        for wf in workflows.iter() {
            for art in wf.artifacts.iter() {
                if art.uuid == artifact_uuid {
                    let truncated_content = if art.content.len() > max_chars {
                        format!("{}... [truncated]", &art.content[..max_chars])
                    } else {
                        art.content.clone()
                    };

                    return Ok(ToolCallResult::json(&json!({
                        "ok": true,
                        "artifact": {
                            "uuid": art.uuid,
                            "name": art.name,
                            "mime_type": art.mime_type,
                            "step_id": art.step_id,
                            "task_id": art.task_id,
                            "creator_name": art.creator_name,
                            "content": truncated_content,
                            "created_at": art.created_at
                        }
                    })));
                }
            }
        }

        Err(ToolError::NotFound(format!(
            "Artifact with UUID '{artifact_uuid}' not found."
        )))
    }
}

/// `workflow.list_artifacts`
pub struct WorkflowListArtifactsTool;

#[async_trait]
impl Tool for WorkflowListArtifactsTool {
    fn name(&self) -> &str {
        "workflow.list_artifacts"
    }

    fn description(&self) -> &str {
        "Lists all artifact files attached to a multi-agent workflow."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "workflow_uuid": {
                    "type": "string",
                    "description": "UUID of the workflow whose artifacts to list (required)"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let workflow_uuid = args
            .get("workflow_uuid")
            .and_then(|v| v.as_str())
            .map(|s| s.trim())
            .unwrap_or("");

        if workflow_uuid.is_empty() {
            return Err(ToolError::Validation(
                "Field \"workflow_uuid\" is required.".to_string(),
            ));
        }

        let workflows = ctx.workflows.read().map_err(|_| {
            ToolError::Execution("Failed to acquire workflows lock".to_string())
        })?;

        let wf = match workflows.iter().find(|w| w.uuid == workflow_uuid) {
            Some(w) => w,
            None => {
                return Err(ToolError::NotFound(format!(
                    "Workflow with UUID '{workflow_uuid}' not found."
                )))
            }
        };

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "workflow_uuid": workflow_uuid,
            "artifacts": wf.artifacts,
            "count": wf.artifacts.len()
        })))
    }
}

/// `workflow.list`
pub struct WorkflowListTool;

#[async_trait]
impl Tool for WorkflowListTool {
    fn name(&self) -> &str {
        "workflow.list"
    }

    fn description(&self) -> &str {
        "Lists multi-agent workflows in the workspace (filter by status: active, completed, paused, failed)."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "status": {
                    "type": "string",
                    "description": "Workflow status filter: active, completed, paused, failed, or leave empty for all"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let status = args.get("status").and_then(|v| v.as_str()).map(|s| s.trim());
        let workflows = ctx.workflows.read().map(|g| g.clone()).unwrap_or_default();

        let filtered: Vec<WorkflowRecord> = workflows
            .into_iter()
            .filter(|w| {
                if let Some(s) = status {
                    if !s.is_empty() && w.status != s {
                        return false;
                    }
                }
                true
            })
            .collect();

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "workflows": filtered,
            "count": filtered.len()
        })))
    }
}

/// `workflow.status`
pub struct WorkflowStatusTool;

#[async_trait]
impl Tool for WorkflowStatusTool {
    fn name(&self) -> &str {
        "workflow.status"
    }

    fn description(&self) -> &str {
        "Shows a multi-agent workflow's status, active step, stepper progress, and step output history."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "workflow_uuid": {
                    "type": "string",
                    "description": "UUID of the workflow"
                },
                "task_id": {
                    "type": "integer",
                    "description": "ID of the local task linked to the workflow"
                }
            }
        })
    }

    fn is_read_only(&self) -> bool {
        true
    }

    fn is_allowed_with_peer_data(&self) -> bool {
        false
    }

    async fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<ToolCallResult, ToolError> {
        let uuid = args
            .get("workflow_uuid")
            .and_then(|v| v.as_str())
            .map(|s| s.trim());
        let _task_id = args.get("task_id").and_then(|v| v.as_i64());

        let workflows = ctx.workflows.read().map_err(|_| {
            ToolError::Execution("Failed to acquire workflows lock".to_string())
        })?;

        let wf = if let Some(u) = uuid {
            workflows.iter().find(|w| w.uuid == u)
        } else {
            workflows.first()
        };

        let wf = match wf {
            Some(w) => w,
            None => {
                return Err(ToolError::NotFound(
                    "Workflow not found. Provide a valid workflow_uuid or task_id.".to_string(),
                ))
            }
        };

        let stepper: Vec<String> = wf
            .steps
            .iter()
            .enumerate()
            .map(|(idx, step)| {
                let st = step.get("status").and_then(|v| v.as_str()).unwrap_or("pending");
                let title = step.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let role = step.get("role").and_then(|v| v.as_str()).unwrap_or("");
                let icon = match st {
                    "completed" => "[v]",
                    "in_progress" => "[*]",
                    "failed" => "[x]",
                    _ => "[ ]",
                };
                format!("{icon} Step {}: {title} ({role}) -> {st}", idx + 1)
            })
            .collect();

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "workflow": wf,
            "stepper": stepper
        })))
    }
}
