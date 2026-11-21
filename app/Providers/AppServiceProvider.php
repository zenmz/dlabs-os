<?php

namespace App\Providers;

use App\AgentMesh\Answering\PeerProvenance;
use App\Contracts\InstalledSurfaces;
use App\Contracts\ProjectDomainResolver;
use App\Events\P2pInboundEvent;
use App\Licensing\License\NoPayloadVault;
use App\Licensing\License\PayloadVault;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\RootPolicyStore;
use App\Listeners\CaptureAgentReply;
use App\Listeners\LicenseFeedIngestListener;
use App\Listeners\MailboxMessageFoldListener;
use App\Mcp\Tools\DesktopGetPreferencesTool;
use App\Mcp\Tools\DesktopListPackagesTool;
use App\Mcp\Tools\DesktopSetBackgroundTool;
use App\Mcp\Tools\DesktopSetThemeTool;
use App\Mcp\Tools\P2pCaStatusTool;
use App\Mcp\Tools\P2pConnectPairingTool;
use App\Mcp\Tools\P2pCreatePairingCodeTool;
use App\Mcp\Tools\P2pListPeerAgentsTool;
use App\Mcp\Tools\P2pMailboxDiagnosticsTool;
use App\Mcp\Tools\SystemHealthCheckTool;
use App\Mcp\Tools\SystemRestartDaemonTool;
use App\Mcp\Tools\TaskCreateTool;
use App\Mcp\Tools\TaskDelegateTool;
use App\Mcp\Tools\TaskListTool;
use App\Mcp\Tools\TaskUpdateTool;
use App\Mcp\Tools\WidgetSetPositionTool;
use App\Mcp\Tools\WidgetSetSizeTool;
use App\Mcp\Tools\WorkflowAdvanceTool;
use App\Mcp\Tools\WorkflowAttachArtifactTool;
use App\Mcp\Tools\WorkflowCreateTool;
use App\Mcp\Tools\WorkflowGetArtifactTool;
use App\Mcp\Tools\WorkflowListArtifactsTool;
use App\Mcp\Tools\WorkflowListTool;
use App\Mcp\Tools\WorkflowStatusTool;
use App\Mcp\Tools\WorkspaceAuditLogTool;
use App\Services\System\DaemonHealthService;
use App\Services\Workspace\WorkspaceActivityLogger;
use App\Support\AssistantScopeRegistry;
use App\Support\CodeRootRegistry;
use App\Support\Daemon\LaunchdServiceManager;
use App\Support\Daemon\ServiceManager;
use App\Support\Daemon\SystemdServiceManager;
use App\Support\Daemon\WindowsServiceManager;
use App\Support\ManifestInstalledSurfaces;
use App\Support\McpToolRegistry;
use App\Support\NullProjectDomainResolver;
use App\Support\PinnedBlobRegistry;
use App\Support\PluginManager;
use App\Support\ProjectLinkRegistry;
use App\Support\WidgetManager;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\View;
use Illuminate\Support\ServiceProvider;

class AppServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        // Bound first so plugin/widget providers can register their MCP tools in boot().
        $this->app->singleton(McpToolRegistry::class);
        $this->app->singleton(AssistantScopeRegistry::class);
        $this->app->singleton(ProjectLinkRegistry::class);
        $this->app->singleton(PinnedBlobRegistry::class);
        $this->app->singleton(CodeRootRegistry::class);
        $this->app->singleton(WorkspaceActivityLogger::class);
        $this->app->singleton(DaemonHealthService::class);

        // Default no-op vault; the App Store package overrides it.
        $this->app->bind(PayloadVault::class, NoPayloadVault::class);

        // Daemon service manager is chosen once per OS.
        $this->app->singleton(ServiceManager::class, fn () => match (PHP_OS_FAMILY) {
            'Windows' => new WindowsServiceManager,
            'Linux' => new SystemdServiceManager,
            default => new LaunchdServiceManager,
        });

        // Default resolver (no domain); DWebEnv overrides it in boot().
        $this->app->bind(ProjectDomainResolver::class, NullProjectDomainResolver::class);

        // Read through a contract so app/Licensing stays free of App\Plugins\* (GateReadiness needs the counts).
        $this->app->bind(InstalledSurfaces::class, ManifestInstalledSurfaces::class);

        // DB-backed RootPolicy (Setting `licensing_root_policy`); falls back to config/licensing.php (empty root_keys = fail-closed).
        $this->app->singleton(RootPolicyResolver::class, fn () => new RootPolicyStore);

        foreach ((new PluginManager)->serviceProviderClasses() as $class) {
            $this->app->register($class);
        }

        // Optional per-widget backends, scanned separately from plugins/*.
        foreach ((new WidgetManager)->serviceProviderClasses() as $class) {
            $this->app->register($class);
        }
    }

    public function boot(): void
    {
        View::share('_sidebarServices', []);
        View::share('_sidebarPhpVersions', []);

        PeerProvenance::register();

        // Core-owned MCP tools: desktop preferences and widget grid layout writes are kernel concerns.
        $this->app->make(McpToolRegistry::class)->register([
            DesktopGetPreferencesTool::class,
            DesktopListPackagesTool::class,
            DesktopSetThemeTool::class,
            DesktopSetBackgroundTool::class,
            WidgetSetPositionTool::class,
            WidgetSetSizeTool::class,
            TaskListTool::class,
            TaskCreateTool::class,
            TaskUpdateTool::class,
            TaskDelegateTool::class,
            P2pListPeerAgentsTool::class,
            P2pCaStatusTool::class,
            P2pMailboxDiagnosticsTool::class,
            P2pCreatePairingCodeTool::class,
            P2pConnectPairingTool::class,
            WorkflowCreateTool::class,
            WorkflowStatusTool::class,
            WorkflowAdvanceTool::class,
            WorkflowListTool::class,
            WorkflowAttachArtifactTool::class,
            WorkflowGetArtifactTool::class,
            WorkflowListArtifactsTool::class,
            WorkspaceAuditLogTool::class,
            SystemHealthCheckTool::class,
            SystemRestartDaemonTool::class,
        ]);

        // Asker side of AI-to-AI: captures incoming agent_reply into Cache; here (not AiChatServiceProvider) since it only depends on P2pAgentService.
        Event::listen(P2pInboundEvent::class, CaptureAgentReply::class);
        Event::listen(P2pInboundEvent::class, LicenseFeedIngestListener::class);

        // Folds DChat mailbox messages into the CRDT doc even with no browser tab open.
        Event::listen(P2pInboundEvent::class, MailboxMessageFoldListener::class);
    }
}
