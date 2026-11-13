<?php

namespace App\Providers;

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
use App\Support\WidgetManager;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\View;
use Illuminate\Support\ServiceProvider;

class AppServiceProvider extends ServiceProvider
{
    public function register(): void
    {
        // Registry tool MCP lintas plugin/widget — di-bind DULU supaya provider plugin/widget
        // bisa mendaftarkan tool-nya di boot() (lihat DlabsServer + McpToolRegistry).
        $this->app->singleton(McpToolRegistry::class);
        $this->app->singleton(PinnedBlobRegistry::class);
        $this->app->singleton(CodeRootRegistry::class);
        $this->app->singleton(WorkspaceActivityLogger::class);
        $this->app->singleton(DaemonHealthService::class);

        // Node tanpa App Store tak menyimpan payload privat apa pun; paket itu
        // yang menimpanya dengan vault sungguhan.
        $this->app->bind(PayloadVault::class, NoPayloadVault::class);

        // Service-manager daemon dipilih sekali per OS tempat DLabsOS berjalan —
        // DaemonManager sendiri tak lagi tahu bentuk launchd/systemd/Task Scheduler.
        $this->app->singleton(ServiceManager::class, fn () => match (PHP_OS_FAMILY) {
            'Windows' => new WindowsServiceManager,
            'Linux' => new SystemdServiceManager,
            default => new LaunchdServiceManager,
        });

        // Default: Project tak berdomain. Plugin web-env (DWebEnv) menimpanya di
        // boot() dengan resolver asli. Di-bind sebelum plugin di-register di bawah.
        $this->app->bind(ProjectDomainResolver::class, NullProjectDomainResolver::class);

        // Katalog permukaan terpasang dibaca lewat kontrak, bukan langsung dari
        // PluginManager: mesin lisensi (GateReadiness) butuh angkanya untuk
        // menghitung dampak pengarmiran gerbang core, tapi app/Licensing wajib
        // tetap 0-dependency ke App\Plugins\* (dijaga LicenseLifecycleTest).
        $this->app->bind(InstalledSurfaces::class, ManifestInstalledSurfaces::class);

        // RootPolicy DB-backed (Setting key `licensing_root_policy`), fallback ke
        // config/licensing.php (root_keys kosong default = fail-closed) selama
        // belum ada row Setting — lihat App\Licensing\Store\RootPolicyStore.
        $this->app->singleton(RootPolicyResolver::class, fn () => new RootPolicyStore);

        foreach ((new PluginManager)->serviceProviderClasses() as $class) {
            $this->app->register($class);
        }

        // Backend paket widget (opsional per-widget, mis. AiChat) — di-scan terpisah
        // dari widgets/*, tak bercampur dengan plugin dock di plugins/*.
        foreach ((new WidgetManager)->serviceProviderClasses() as $class) {
            $this->app->register($class);
        }
    }

    public function boot(): void
    {
        View::share('_sidebarServices', []);
        View::share('_sidebarPhpVersions', []);

        // Tool MCP milik CORE langsung (bukan plugin/widget) — preferensi desktop
        // (background/tema) adalah kernel, bukan kapabilitas paket mana pun. Aksi
        // tulis layout grid widget (rail/overlay) juga lintas-widget, jadi di sini
        // juga — sisi BACA-nya (get_layout) sudah digabung ke get_desktop_context
        // (widget AiChat) supaya tak ada dua tool "keadaan desktop" yang tumpang tindih.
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

        // Jalur AI↔AI (lihat AskPeerAgentTool widget AiChat) — sisi PENANYA: tangkap
        // agent_reply masuk (via `p2p:listen`) & taruh di Cache. Core-safe (cuma
        // depend ke P2pAgentService, bukan widget), makanya di sini bukan di
        // AiChatServiceProvider (yang punya sisi PENJAWAB, HandleAgentQuery).
        Event::listen(P2pInboundEvent::class, CaptureAgentReply::class);
        Event::listen(P2pInboundEvent::class, LicenseFeedIngestListener::class);

        // Spine keandalan DChat 1:1 (WS-A) — fold pesan mailbox ke doc CRDT walau tak ada
        // tab browser terbuka, supaya pesan SAMPAI+tersimpan meski app penerima tertutup.
        Event::listen(P2pInboundEvent::class, MailboxMessageFoldListener::class);
    }
}
