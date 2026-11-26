use std::sync::Arc;

use serde_json::Value;

pub mod desktop;
pub mod desktop_ascii;
pub mod dsystem;
pub mod desktop_context;
pub mod metrics;
pub mod p2p;
pub mod system;
pub mod task;
pub mod widget;
pub mod workflow;
pub mod workspace;

pub use desktop::*;
pub use metrics::*;
pub use dsystem::{DSystemListItemsTool, DSystemUninstallTool};
pub use desktop_context::GetDesktopContextTool;
pub use p2p::*;
pub use system::*;
pub use task::*;
pub use widget::*;
pub use workflow::*;
pub use workspace::*;

use crate::registry::ToolRegistry;
use crate::tool::ToolError;

pub fn register_all_core_tools(registry: &ToolRegistry) {
    registry.register(Arc::new(DesktopGetPreferencesTool));
    registry.register(Arc::new(DesktopListPackagesTool));
    registry.register(Arc::new(DesktopSetBackgroundTool));
    registry.register(Arc::new(DesktopSetThemeTool));

    registry.register(Arc::new(P2pCaStatusTool));
    registry.register(Arc::new(P2pConnectPairingTool));
    registry.register(Arc::new(P2pCreatePairingCodeTool));
    registry.register(Arc::new(P2pListPeerAgentsTool));
    registry.register(Arc::new(P2pMailboxDiagnosticsTool));

    registry.register(Arc::new(DSystemListItemsTool));
    registry.register(Arc::new(DSystemUninstallTool));

    registry.register(Arc::new(SystemHealthCheckTool));
    registry.register(Arc::new(SystemRestartDaemonTool));

    registry.register(Arc::new(TaskCreateTool));
    registry.register(Arc::new(TaskDelegateTool));
    registry.register(Arc::new(TaskListTool));
    registry.register(Arc::new(TaskUpdateTool));

    registry.register(Arc::new(WidgetSetPositionTool));
    registry.register(Arc::new(WidgetSetSizeTool));

    registry.register(Arc::new(WorkflowAdvanceTool));
    registry.register(Arc::new(WorkflowAttachArtifactTool));
    registry.register(Arc::new(WorkflowCreateTool));
    registry.register(Arc::new(WorkflowGetArtifactTool));
    registry.register(Arc::new(WorkflowListArtifactsTool));
    registry.register(Arc::new(WorkflowListTool));
    registry.register(Arc::new(WorkflowStatusTool));

    registry.register(Arc::new(WorkspaceAuditLogTool));
}

/// A string argument the way a loose cast reads it: numbers and booleans as text, absent or null as empty.
pub(crate) fn text_arg(args: &Value, key: &str) -> String {
    match args.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(true)) => "1".to_string(),
        _ => String::new(),
    }
}

/// An integer argument from a number or a numeric string; 0 when absent or not numeric.
pub(crate) fn int_arg(args: &Value, key: &str) -> i64 {
    match args.get(key) {
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<f64>().map(|f| f as i64).unwrap_or(0),
        Some(Value::Bool(true)) => 1,
        _ => 0,
    }
}

/// A truthy argument: present and not null, false, 0, or empty.
pub(crate) fn truthy_arg(args: &Value, key: &str) -> bool {
    match args.get(key) {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty() && s != "0",
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(_) => true,
    }
}

/// A database timestamp (`YYYY-MM-DD HH:MM:SS`) in ISO-8601 with microseconds and `Z`; other values unchanged.
pub(crate) fn iso_timestamp(value: &Value) -> Value {
    match value.as_str() {
        Some(s) if s.len() == 19 && s.as_bytes()[10] == b' ' => {
            Value::String(format!("{}T{}.000000Z", &s[..10], &s[11..]))
        }
        _ => value.clone(),
    }
}

pub(crate) fn backend_error(error: String) -> ToolError {
    ToolError::Execution(error)
}

/// A peer-written name or title for one line of a tool result: no control characters, no marker look-alikes, capped.
pub fn untrusted_line(text: &str, max: usize) -> String {
    let mut spaced = String::with_capacity(text.len());
    let mut in_gap = false;
    for ch in text.chars() {
        if ch.is_control() || ch.is_whitespace() || matches!(ch, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}') {
            if !in_gap {
                spaced.push(' ');
            }
            in_gap = true;
        } else {
            spaced.push(ch);
            in_gap = false;
        }
    }
    let mut clean = String::with_capacity(spaced.len());
    let chars: Vec<char> = spaced.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let run = chars[i..].iter().take_while(|c| **c == ch).count();
        if (ch == '<' || ch == '>') && run >= 3 {
            i += run;
            continue;
        }
        clean.extend(std::iter::repeat_n(ch, run));
        i += run;
    }
    let clean = clean.trim().replace('@', "＠");
    if clean.chars().count() > max {
        let mut capped: String = clean.chars().take(max.saturating_sub(1)).collect();
        capped.push('…');
        capped
    } else {
        clean
    }
}
