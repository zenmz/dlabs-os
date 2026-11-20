<script>
    // Shell DChat: buat seam p2p (service) + focus store + hub store terdekomposisi
    // (stores/index.js), sediakan context, wire event daemon, render Sidebar + ChatMain.
    // Domain = stores/* (identity/contacts/presence/groups/conversations), UI-ephemeral =
    // stores/view.svelte.js, p2p = service.js. Facade `chat` = delegasi tipis utk komponen.
    import { onMount, onDestroy } from 'svelte';
    import { get } from 'svelte/store';
    import { EmptyState } from '@dlabsos/ui';
    import Sidebar from './components/Sidebar.svelte';
    import ChatMain from './components/ChatMain.svelte';
    import PeerMap from './components/PeerMap.svelte';
    import ComposeDialog from './components/ComposeDialog.svelte';
    import SettingsDialog from './components/SettingsDialog.svelte';
    import RenameContactDialog from './components/RenameContactDialog.svelte';
    import DocumentDialog from './components/DocumentDialog.svelte';
    import AddMembersDialog from './components/AddMembersDialog.svelte';
    import RenameGroupDialog from './components/RenameGroupDialog.svelte';
    import ShareView from './components/ShareView.svelte';
    import { createDchatService } from './service.js';
    import { createFocusStore } from './stores/focus.svelte.js';
    import { createStores } from './stores/index.js';
    import { provideDchat } from './context.js';
    import { takePendingCallOffer } from '@dlabsos/kernel/desktop/p2pCallNotify.js';
    import { windows } from '@dlabsos/kernel/desktop/windowStore.js';
    import { ensureOwnerCatalog, kinds, ready as cardsReady } from '@dlabsos/kernel/lib/cardRegistry.js';
    import { parseShare } from './lib/share.js';
    import { SHARE_KEY_PREFIX, windowRole, withoutShare } from './lib/windowRole.js';
    import './dchat.css';

    export let ctx;

    const p2p = ctx?.p2p ?? null;
    const svc = p2p ? createDchatService(p2p) : null;
    const focus = createFocusStore(ctx?.windowId);
    const engine = svc
        ? createStores({ svc, focus, ctx, dialogs: { ComposeDialog, SettingsDialog, RenameContactDialog, DocumentDialog, AddMembersDialog, RenameGroupDialog } })
        : null;
    const hub = engine?.hub ?? null;
    const view = hub?.view ?? null;

    if (hub) provideDchat({ ctx, svc, focus, hub, chat: hub.chat, view });

    const record = get(windows).find((w) => w.id === ctx?.windowId) ?? null;
    const role = windowRole(record);
    const shareMode = role === 'share';
    let booted = false;
    let alive = true;

    // A persisted share request on a non-share window is only cleared: every tab mounts that record, so spawning here would duplicate it.
    function clearShare(args) {
        if (args?.share == null) return;
        ctx.window?.setArgs?.(withoutShare(args));
    }

    // A live request arrives in exactly one tab, so that tab gives it a share window of its own.
    function moveShareOut(args) {
        if (args?.share == null) return;
        clearShare(args);
        const request = parseShare(args.share);
        if (!request || !ctx?.openWindow) return;
        ctx.openWindow({
            pluginSlug: 'dchat',
            instanceKey: SHARE_KEY_PREFIX + request.nonce,
            title: get(ctx.t)('share.title'),
            args: { share: args.share },
        });
    }

    async function loadCardPreviews() {
        try {
            await cardsReady();
            await Promise.allSettled([...kinds()].map(ensureOwnerCatalog));
            if (alive) hub.conversations.refreshCardPreviews();
        } catch (error) {
            console.warn('[dchat] card registry unavailable', error);
        }
    }

    let teardown = null, unsubSignal = null, offArgs = null;
    onMount(async () => {
        if (!engine) return;
        if (!shareMode) {
            clearShare(ctx.args);
            offArgs = ctx.window?.onArgs?.(moveShareOut) ?? null;
        }
        const isAlive = () => alive;
        await (shareMode ? engine.bootLight(isAlive) : engine.boot(isAlive));
        if (!alive) return;
        booted = true;
        if (shareMode) return;
        teardown = engine.wireEvents();
        if (role === 'main') {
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
        }
        loadCardPreviews();
    });
    onDestroy(() => {
        alive = false;
        if (offArgs) offArgs();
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
{:else if shareMode}
    <div class="dcv">
        <ShareView share={ctx?.args?.share} {booted} />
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
