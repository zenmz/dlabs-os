<?php

namespace App\Providers;

use App\Contracts\InstalledSurfaces;
use App\Contracts\ProjectDomainResolver;
use App\Events\CertRevoked;
use App\Events\P2pInboundEvent;
use App\Licensing\Store\RootPolicyResolver;
use App\Licensing\Store\RootPolicyStore;
use App\Listeners\CaptureAgentReply;
use App\Listeners\CatalogFeedIngestListener;
use App\Listeners\DChatMessageMailboxListener;
use App\Listeners\DMarketOrderMailboxListener;
use App\Listeners\LicenseBundleMailboxListener;
use App\Listeners\LicenseFeedIngestListener;
use App\Listeners\ListingFeedIngestListener;
use App\Listeners\ListingSearchMailboxListener;
use App\Listeners\PurgeRevokedCertArtifacts;
use App\Listeners\WalletFeedIngestListener;
use App\Mcp\Tools\DesktopGetPreferencesTool;
use App\Mcp\Tools\DesktopSetBackgroundTool;
use App\Mcp\Tools\DesktopSetThemeTool;
use App\Mcp\Tools\WidgetSetPositionTool;
use App\Mcp\Tools\WidgetSetSizeTool;
use App\Support\ManifestInstalledSurfaces;
use App\Support\McpToolRegistry;
use App\Support\NullProjectDomainResolver;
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
            DesktopSetThemeTool::class,
            DesktopSetBackgroundTool::class,
            WidgetSetPositionTool::class,
            WidgetSetSizeTool::class,
        ]);

        // Jalur AI↔AI (lihat AskPeerAgentTool widget AiChat) — sisi PENANYA: tangkap
        // agent_reply masuk (via `p2p:listen`) & taruh di Cache. Core-safe (cuma
        // depend ke P2pAgentService, bukan widget), makanya di sini bukan di
        // AiChatServiceProvider (yang punya sisi PENJAWAB, HandleAgentQuery).
        Event::listen(P2pInboundEvent::class, CaptureAgentReply::class);

        // Ingest LicenseChain forest (Fase 2) — filter sendiri type=feed + topic
        // LicenseTopic di dalam listener (lihat App\Listeners\LicenseFeedIngestListener).
        Event::listen(P2pInboundEvent::class, LicenseFeedIngestListener::class);

        // Ingest MarketStore forest katalog (slice 6A) — mirror persis di atas,
        // filter sendiri type=feed + topic CatalogTopic (lihat CatalogFeedIngestListener).
        Event::listen(P2pInboundEvent::class, CatalogFeedIngestListener::class);

        // Ingest listing marketplace (M1) — beda dari katalog: feed PER-PENJUAL,
        // jadi listener mencocokkan feed_id ke daftar penjual yang diikuti
        // (lihat App\Listeners\ListingFeedIngestListener).
        Event::listen(P2pInboundEvent::class, ListingFeedIngestListener::class);

        // Pencarian fan-out marketplace (M2) — query & jawaban lewat mailbox, bukan
        // feed: query berumur pendek dan 1:1, tak layak di-gossip & disimpan peer.
        Event::listen(P2pInboundEvent::class, ListingSearchMailboxListener::class);

        // Terima LicenseBundle privat via mailbox generik kernel (Fase 4) — filter
        // sendiri type=mailbox+app+msg_type di dalam listener, verifikasi+ingest
        // 100% offline via LicenseBundleImporter (Fase 3, reuse apa adanya).
        Event::listen(P2pInboundEvent::class, LicenseBundleMailboxListener::class);

        // Order protocol P2P (Fase 6B) — filter sendiri type=mailbox+app di dalam
        // listener, dispatch ke OrderService::ingest*() berdasar msg_type.
        Event::listen(P2pInboundEvent::class, DMarketOrderMailboxListener::class);

        // Replikasi pool DWallet (F3) — block ke feed ledger, event directory
        // (tersegel) ke feed directory. Listener menyaring sendiri app+feed_id
        // pool node ini; node yang tidak ikut pool mana pun berhenti di saringan
        // itu tanpa menyentuh store.
        Event::listen(P2pInboundEvent::class, WalletFeedIngestListener::class);

        // Cert dicabut ⇒ artefak katalog/paket dari cert itu ikut lenyap. Sebelum
        // ini revocation cuma berlaku saat ingest, jadi cert yang dicabut BELAKANGAN
        // tak menutup offer yang terlanjur valid (lihat PurgeRevokedCertArtifacts).
        Event::listen(CertRevoked::class, PurgeRevokedCertArtifacts::class);

        // Spine keandalan DChat 1:1 (WS-A) — fold pesan mailbox ke doc CRDT walau tak ada
        // tab browser terbuka, supaya pesan SAMPAI+tersimpan meski app penerima tertutup.
        Event::listen(P2pInboundEvent::class, DChatMessageMailboxListener::class);
    }
}
