use std::sync::Arc;

pub mod desktop;
pub mod p2p;
pub mod system;
pub mod task;
pub mod widget;
pub mod workflow;
pub mod workspace;

pub use desktop::*;
pub use p2p::*;
pub use system::*;
pub use task::*;
pub use widget::*;
pub use workflow::*;
pub use workspace::*;

use crate::registry::ToolRegistry;

pub fn register_all_core_tools(registry: &ToolRegistry) {
    // 4 desktop tools
    registry.register(Arc::new(DesktopGetPreferencesTool));
    registry.register(Arc::new(DesktopListPackagesTool));
    registry.register(Arc::new(DesktopSetBackgroundTool));
    registry.register(Arc::new(DesktopSetThemeTool));

    // 5 p2p tools
    registry.register(Arc::new(P2pCaStatusTool));
    registry.register(Arc::new(P2pConnectPairingTool));
    registry.register(Arc::new(P2pCreatePairingCodeTool));
    registry.register(Arc::new(P2pListPeerAgentsTool));
    registry.register(Arc::new(P2pMailboxDiagnosticsTool));

    // 2 system tools
    registry.register(Arc::new(SystemHealthCheckTool));
    registry.register(Arc::new(SystemRestartDaemonTool));

    // 4 task tools
    registry.register(Arc::new(TaskCreateTool));
    registry.register(Arc::new(TaskDelegateTool));
    registry.register(Arc::new(TaskListTool));
    registry.register(Arc::new(TaskUpdateTool));

    // 2 widget tools
    registry.register(Arc::new(WidgetSetPositionTool));
    registry.register(Arc::new(WidgetSetSizeTool));

    // 7 workflow tools
    registry.register(Arc::new(WorkflowAdvanceTool));
    registry.register(Arc::new(WorkflowAttachArtifactTool));
    registry.register(Arc::new(WorkflowCreateTool));
    registry.register(Arc::new(WorkflowGetArtifactTool));
    registry.register(Arc::new(WorkflowListArtifactsTool));
    registry.register(Arc::new(WorkflowListTool));
    registry.register(Arc::new(WorkflowStatusTool));

    // 1 workspace tool
    registry.register(Arc::new(WorkspaceAuditLogTool));
}
