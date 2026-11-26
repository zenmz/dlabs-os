use async_trait::async_trait;
use serde_json::{json, Map, Value};

use crate::backend::{NewArtifact, NewWorkflow, WorkflowKey};
use crate::protocol::ToolCallResult;
use crate::tool::{carries_peer_data, Tool, ToolContext, ToolError};
use crate::tools::{backend_error, int_arg, iso_timestamp, text_arg, truthy_arg};

fn steps(workflow: &Value) -> &[Value] {
    workflow.get("steps").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn current_step_index(workflow: &Value) -> i64 {
    workflow.get("current_step_index").and_then(Value::as_i64).unwrap_or(0)
}

fn current_step(workflow: &Value) -> Value {
    usize::try_from(current_step_index(workflow))
        .ok()
        .and_then(|i| steps(workflow).get(i).cloned())
        .unwrap_or(Value::Null)
}

fn field(row: &Value, key: &str) -> Value {
    row.get(key).cloned().unwrap_or(Value::Null)
}

async fn find_workflow(ctx: &ToolContext, uuid: &str) -> Result<Value, ToolError> {
    ctx.backend()
        .find_workflow(WorkflowKey::Uuid(uuid.to_string()))
        .await
        .map_err(backend_error)?
        .ok_or_else(|| ToolError::NotFound(format!("Workflow with UUID '{uuid}' not found.")))
}

/// Marks the reading chat when the workflow came from peers or from a marked chat.
async fn mark_if_carried(ctx: &ToolContext, workflows: &[Value]) {
    if workflows.iter().any(carries_peer_data) {
        ctx.mark_tainted().await;
    }
}

/// `workflow.advance`
pub struct WorkflowAdvanceTool;

#[async_trait]
impl Tool for WorkflowAdvanceTool {
    fn name(&self) -> &str {
        "workflow.advance"
    }

    fn description(&self) -> &str {
        "Completes the active workflow step, records artifact output, and advances the workflow; the next step goes to its assignee, or to a local task when it has none."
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
        let uuid = text_arg(args, "workflow_uuid");
        let summary = text_arg(args, "summary").trim().to_string();

        if uuid.is_empty() {
            return Err(ToolError::Validation("Field \"workflow_uuid\" is required.".to_string()));
        }
        if summary.is_empty() {
            return Err(ToolError::Validation(
                "Field \"summary\" (work result) is required.".to_string(),
            ));
        }

        let workflow = find_workflow(ctx, &uuid).await?;
        let status = workflow.get("status").and_then(Value::as_str).unwrap_or_default();
        if status != "active" {
            return Err(ToolError::Validation(format!("Workflow is not active (status: {status}).")));
        }

        let artifacts = match args.get("artifacts") {
            Some(v @ (Value::Array(_) | Value::Object(_))) => v.clone(),
            _ => json!([]),
        };
        let id = workflow.get("id").and_then(Value::as_i64).unwrap_or_default();
        let advanced = ctx
            .backend()
            .advance_workflow(id, json!({ "summary": summary, "artifacts": artifacts }), ctx.tracked_taint())
            .await
            .map_err(backend_error)?;
        let wf = &advanced.workflow;
        let status = wf.get("status").and_then(Value::as_str).unwrap_or_default();

        let mut out = json!({
            "ok": true,
            "message": format!("Step completed. Workflow status: {status}"),
            "workflow": {
                "uuid": field(wf, "uuid"),
                "status": status,
                "current_step_index": current_step_index(wf),
                "total_steps": steps(wf).len(),
                "delegation": advanced.delegation,
            }
        });
        if let Some(note) = advanced.note {
            out["delegation_note"] = json!(note);
        }
        Ok(ToolCallResult::json(&out))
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
        let uuid = text_arg(args, "workflow_uuid");
        let name = text_arg(args, "name").trim().to_string();
        let content = text_arg(args, "content");

        if uuid.is_empty() {
            return Err(ToolError::Validation("Field \"workflow_uuid\" is required.".to_string()));
        }
        if name.is_empty() {
            return Err(ToolError::Validation("Field \"name\" (file name) is required.".to_string()));
        }
        if content.is_empty() {
            return Err(ToolError::Validation(
                "Field \"content\" (file content) is required.".to_string(),
            ));
        }

        let workflow = find_workflow(ctx, &uuid).await?;
        let step_id = if truthy_arg(args, "step_id") {
            Some(text_arg(args, "step_id"))
        } else {
            current_step(&workflow).get("step_id").and_then(Value::as_str).map(str::to_string)
        };
        let task_id = truthy_arg(args, "task_id").then(|| int_arg(args, "task_id"));
        let creator_name = if truthy_arg(args, "creator_name") {
            text_arg(args, "creator_name")
        } else {
            "AI Assistant".to_string()
        };
        let mime_type = truthy_arg(args, "mime_type").then(|| text_arg(args, "mime_type"));

        let artifact = ctx
            .backend()
            .store_artifact(NewArtifact {
                workflow_uuid: uuid,
                name: name.clone(),
                content,
                mime_type,
                step_id,
                task_id,
                creator_name,
                peer_data: ctx.tracked_taint(),
            })
            .await
            .map_err(backend_error)?;

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "message": format!("Artifact '{name}' saved and attached to the workflow."),
            "artifact": {
                "uuid": field(&artifact, "uuid"),
                "name": field(&artifact, "name"),
                "hash": field(&artifact, "hash"),
                "mime_type": field(&artifact, "mime_type"),
                "size_bytes": field(&artifact, "size_bytes"),
                "formatted_size": field(&artifact, "formatted_size"),
                "workflow_step_id": field(&artifact, "workflow_step_id"),
                "creator_name": field(&artifact, "creator_name"),
            }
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
                "assignees": {
                    "type": "object",
                    "description": "Trusted contact per role, as endpoint id or exact name, e.g. {\"backend\": \"Rina\"}; a role without one stays on this node. Set only when the owner named the person."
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
        let title = text_arg(args, "title").trim().to_string();
        if title.is_empty() {
            return Err(ToolError::Validation("Field \"title\" is required.".to_string()));
        }

        let object = |key: &str| match args.get(key) {
            Some(Value::Object(map)) => map.clone(),
            _ => Map::new(),
        };
        let description = match args.get("description") {
            None | Some(Value::Null) => None,
            Some(_) => Some(text_arg(args, "description")),
        };
        let assignees = object("assignees");
        let names_peer = assignees.values().any(|v| !v.is_null() && v.as_str() != Some(""));
        if names_peer && ctx.is_tainted() {
            return Err(ToolError::PeerDataGuardrail(
                "This chat already contains data from other people, so it cannot send work to peers. The owner can delegate from the task list, or start a new chat.".to_string(),
            ));
        }

        let workflow = ctx
            .backend()
            .create_workflow(
                NewWorkflow {
                    title,
                    description,
                    assignees,
                    initial_context: object("initial_context"),
                    created_by: "AI Agent".to_string(),
                },
                ctx.tracked_taint(),
            )
            .await
            .map_err(backend_error)?;

        let wf_title = workflow.get("title").and_then(Value::as_str).unwrap_or_default();
        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "message": format!("Workflow '{wf_title}' created."),
            "workflow": {
                "id": field(&workflow, "id"),
                "uuid": field(&workflow, "uuid"),
                "title": wf_title,
                "status": field(&workflow, "status"),
                "current_step": current_step(&workflow),
                "total_steps": steps(&workflow).len(),
            }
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
        let id = text_arg(args, "artifact_uuid").trim().to_string();
        if id.is_empty() {
            return Err(ToolError::Validation("Field \"artifact_uuid\" is required.".to_string()));
        }

        let backend = ctx.backend();
        let artifact = backend
            .find_artifact(&id)
            .await
            .map_err(backend_error)?
            .ok_or_else(|| ToolError::NotFound(format!("Artifact with identifier '{id}' not found.")))?;

        if let Some(workflow_id) = artifact.get("workflow_id").and_then(Value::as_i64)
            && let Some(workflow) = backend.find_workflow(WorkflowKey::Id(workflow_id)).await.map_err(backend_error)?
        {
            mark_if_carried(ctx, &[workflow]).await;
        }

        let max_chars = match int_arg(args, "max_chars") {
            0 => 20000,
            n => n.max(0),
        } as usize;
        let artifact_uuid = artifact.get("uuid").and_then(Value::as_str).unwrap_or_default();
        let preview = backend
            .preview_artifact(artifact_uuid, max_chars)
            .await
            .map_err(backend_error)?;

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "artifact": preview
        })))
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
        let uuid = text_arg(args, "workflow_uuid").trim().to_string();
        if uuid.is_empty() {
            return Err(ToolError::Validation("Field \"workflow_uuid\" is required.".to_string()));
        }

        let workflow = find_workflow(ctx, &uuid).await?;
        mark_if_carried(ctx, std::slice::from_ref(&workflow)).await;

        let id = workflow.get("id").and_then(Value::as_i64).unwrap_or_default();
        let artifacts: Vec<Value> = ctx
            .backend()
            .list_artifacts(id)
            .await
            .map_err(backend_error)?
            .iter()
            .map(|art| {
                json!({
                    "uuid": field(art, "uuid"),
                    "name": field(art, "name"),
                    "hash": field(art, "hash"),
                    "mime_type": field(art, "mime_type"),
                    "size_bytes": field(art, "size_bytes"),
                    "formatted_size": field(art, "formatted_size"),
                    "workflow_step_id": field(art, "workflow_step_id"),
                    "creator_type": field(art, "creator_type"),
                    "creator_name": field(art, "creator_name"),
                    "is_textual": field(art, "is_textual"),
                    "created_at": iso_timestamp(&field(art, "created_at")),
                })
            })
            .collect();

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "workflow_uuid": uuid,
            "total_artifacts": artifacts.len(),
            "artifacts": artifacts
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
        let status = args
            .get("status")
            .and_then(Value::as_str)
            .filter(|s| ["active", "completed", "paused", "failed"].contains(s));

        let page = ctx.backend().list_workflows(status).await.map_err(backend_error)?;
        mark_if_carried(ctx, &page.workflows).await;

        let workflows: Vec<Value> = page
            .workflows
            .iter()
            .map(|wf| {
                let cur = current_step(wf);
                json!({
                    "id": field(wf, "id"),
                    "uuid": field(wf, "uuid"),
                    "title": field(wf, "title"),
                    "status": field(wf, "status"),
                    "current_step_index": current_step_index(wf),
                    "total_steps": steps(wf).len(),
                    "current_step_role": field(&cur, "role"),
                    "current_step_title": field(&cur, "title"),
                    "created_by": field(wf, "created_by"),
                    "created_at": iso_timestamp(&field(wf, "created_at")),
                })
            })
            .collect();

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "summary": page.summary,
            "workflows": workflows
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
        let backend = ctx.backend();
        let workflow = if truthy_arg(args, "workflow_uuid") {
            backend
                .find_workflow(WorkflowKey::Uuid(text_arg(args, "workflow_uuid")))
                .await
                .map_err(backend_error)?
        } else if truthy_arg(args, "task_id") {
            let task = backend.find_task(int_arg(args, "task_id")).await.map_err(backend_error)?;
            match task.and_then(|t| t.get("workflow_id").and_then(Value::as_i64)) {
                Some(id) => backend.find_workflow(WorkflowKey::Id(id)).await.map_err(backend_error)?,
                None => None,
            }
        } else {
            None
        };
        let Some(workflow) = workflow else {
            return Err(ToolError::NotFound(
                "Workflow not found. Provide a valid workflow_uuid or task_id.".to_string(),
            ));
        };
        mark_if_carried(ctx, std::slice::from_ref(&workflow)).await;

        let stepper: Vec<String> = steps(&workflow)
            .iter()
            .enumerate()
            .map(|(idx, s)| {
                let text = |key: &str| s.get(key).and_then(Value::as_str).unwrap_or_default();
                let icon = match text("status") {
                    "completed" => "[v]",
                    "in_progress" => "[*]",
                    "failed" => "[x]",
                    _ => "[ ]",
                };
                format!("{icon} Step {}: {} ({}) -> {}", idx + 1, text("title"), text("role"), text("status"))
            })
            .collect();

        Ok(ToolCallResult::json(&json!({
            "ok": true,
            "workflow": {
                "uuid": field(&workflow, "uuid"),
                "title": field(&workflow, "title"),
                "status": field(&workflow, "status"),
                "current_step_index": current_step_index(&workflow),
                "total_steps": steps(&workflow).len(),
                "current_step": current_step(&workflow),
                "stepper_summary": stepper.join("\n"),
                "context": field(&workflow, "context"),
            }
        })))
    }
}
