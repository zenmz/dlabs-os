<script>
    // Shell: builds the p2p seam, focus store and hub store, provides context, wires daemon events, renders Sidebar + ChatMain.
    import { onMount, onDestroy } from 'svelte';
    import { get } from 'svelte/store';
    import { EmptyState } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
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
    import { takePendingCallOffer } from './notify/calls.js';
    import { startNotifyDirectory } from './stores/notifyDirectory.svelte.js';
    import { windows } from '@dlabsos/kernel/desktop/windowStore.js';
    import { ensureOwnerCatalog, kinds, ready as cardsReady } from '@dlabsos/kernel/lib/cardRegistry.js';
    import { parseShare } from './lib/share.js';
    import { SHARE_KEY_PREFIX, windowRole, withoutShare } from './lib/windowRole.js';
    import './dchat.css';

    export let ctx;

    const t = scopedT('dchat');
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

    // Groups load after boot returns, so a topic from a notification click may need a moment to appear.
    async function openTopic(topic) {
        for (let i = 0; i < 20 && alive; i++) {
            const conv = hub.chat.convList.find((c) => c.topic === topic);
            if (conv) { await view.selectConversation(conv); return; }
            await new Promise((r) => setTimeout(r, 150));
        }
    }

    // A notification click opens this window with `{topic}` (openIntent); the topic is consumed once.
    function takeTopic(args) {
        if (role !== 'main' || typeof args?.topic !== 'string') return;
        const { topic, ...rest } = args;
        ctx.window?.setArgs?.(Object.keys(rest).length ? rest : null);
        if (booted) openTopic(topic);
        else pendingTopic = topic;
    }

    let pendingTopic = null;
    let teardown = null, unsubSignal = null, offArgs = null, stopNotifyDirectory = null;
    onMount(async () => {
        if (!engine) return;
        if (!shareMode) {
            clearShare(ctx.args);
            offArgs = ctx.window?.onArgs?.((args) => { moveShareOut(args); takeTopic(args); }) ?? null;
        }
        const isAlive = () => alive;
        await (shareMode ? engine.bootLight(isAlive) : engine.boot(isAlive));
        if (!alive) return;
        booted = true;
        if (shareMode) return;
        teardown = engine.wireEvents();
        if (role === 'main') {
            unsubSignal = svc.on('signal', view.onCallSignal); // call signal = UI, separate wire
            // The offer behind a call notification arrived before the listener above existed, so it is drained here.
            const pendingOffer = takePendingCallOffer();
            if (pendingOffer) {
                ctx.notify.stopRingtone?.();
                view.onCallSignal(pendingOffer);
            }
            stopNotifyDirectory = startNotifyDirectory(hub, ctx.windowId, ctx.notify);
            takeTopic(ctx.args);
            if (pendingTopic) openTopic(pendingTopic);
            pendingTopic = null;
            // onActive (blur→focus): mark read + close PiP. onInactive (focus→blur): show PiP if a video call is active.
            focus.start(
                () => {
                    hub.conversations.flushRead();
                    if (hub.conversations.currentTopic) ctx.notify.resolve({ group_key: hub.conversations.currentTopic }).catch(() => {});
                    view.onWindowFocused();
                },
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
        if (stopNotifyDirectory) stopNotifyDirectory();
        engine?.destroy();
        focus.stop();
    });
</script>

{#if !p2p}
    <div class="dcv-fallback">
        <EmptyState icon="wifi-off" title={$t('ui.app.unavailable')} description={$t('ui.app.unavailableDesc')} />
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
