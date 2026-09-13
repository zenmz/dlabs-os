<script>
    // Shell DChat: buat seam p2p (service) + focus store + hub store terdekomposisi
    // (stores/index.js), sediakan context, wire event daemon, render Sidebar + ChatMain.
    // Domain = stores/* (identity/contacts/presence/groups/conversations), UI-ephemeral =
    // stores/view.svelte.js, p2p = service.js. Facade `chat` = delegasi tipis utk komponen.
    import { onMount, onDestroy } from 'svelte';
    import { EmptyState } from '@dlabsos/ui';
    import Sidebar from './components/Sidebar.svelte';
    import ChatMain from './components/ChatMain.svelte';
    import PeerMap from './components/PeerMap.svelte';
    import ComposeDialog from './components/ComposeDialog.svelte';
    import SettingsDialog from './components/SettingsDialog.svelte';
    import RenameContactDialog from './components/RenameContactDialog.svelte';
    import { createDchatService } from './service.js';
    import { createFocusStore } from './stores/focus.svelte.js';
    import { createStores } from './stores/index.js';
    import { provideDchat } from './context.js';
    import { takePendingCallOffer } from '@dlabsos/kernel/desktop/p2pCallNotify.js';
    import './dchat.css';

    export let ctx;

    const p2p = ctx?.p2p ?? null;
    const svc = p2p ? createDchatService(p2p) : null;
    const focus = createFocusStore(ctx?.windowId);
    const engine = svc
        ? createStores({ svc, focus, ctx, dialogs: { ComposeDialog, SettingsDialog, RenameContactDialog } })
        : null;
    const hub = engine?.hub ?? null;
    const view = hub?.view ?? null;

    if (hub) provideDchat({ ctx, svc, focus, hub, chat: hub.chat, view });

    let teardown = null, unsubSignal = null;
    onMount(async () => {
        if (!engine) return;
        await engine.boot();
        teardown = engine.wireEvents();
        unsubSignal = svc.on('signal', view.onCallSignal); // signal (call) = UI, wire terpisah
        // Window baru dibuka dari notifikasi panggilan (kernel p2pCallNotify)? Sambungkan offer
        // yang tertunda — listener di atas belum aktif saat offer itu tiba.
        const pendingOffer = takePendingCallOffer();
        if (pendingOffer) view.onCallSignal(pendingOffer);
        // onActive (blur→fokus): tandai dibaca + tutup PiP. onInactive (fokus→blur): tampilkan
        // PiP kalau call video sedang aktif (lihat view.svelte.js).
        focus.start(
            () => { hub.conversations.flushRead(); view.onWindowFocused(); },
            view.onWindowBlurred,
        );
    });
    onDestroy(() => {
        if (teardown) teardown();
        if (unsubSignal) unsubSignal();
        engine?.destroy();
        focus.stop();
    });
</script>

{#if !p2p}
    <div class="dcv-fallback">
        <EmptyState icon="wifi-off" title="P2P tidak tersedia" description="Core communication belum siap. Coba muat ulang workspace." />
    </div>
{:else if ctx?.args?.view === 'peer-map'}
    <div class="dcv dcv-peer-mode">
        <PeerMap />
    </div>
{:else}
    <div class="dcv">
        <Sidebar />
        <ChatMain />
    </div>
{/if}
