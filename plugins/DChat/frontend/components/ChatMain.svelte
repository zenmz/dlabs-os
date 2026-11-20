<script>
    // Main panel: empty-state OR (header + search bar + message list + FAB + composer) + call/lightbox overlays.
    import { Icon } from '@dlabsos/ui';
    import CallPanel from './CallPanel.svelte';
    import MediaViewer from './MediaViewer.svelte';
    import ThreadHeader from './ThreadHeader.svelte';
    import MessageList from './MessageList.svelte';
    import Composer from './Composer.svelte';
    import PeerSigil from './PeerSigil.svelte';
    import { useDchat } from '../context.js';

    const { ctx, chat, view, svc } = useDchat();
    const tt = ctx.t;
</script>

<section class="dcv-main">
    {#if !chat.selected}
        <div class="dcv-empty-canvas">
            <div class="dcv-empty-lockup">
                <div class="dcv-empty-orb"><PeerSigil id={chat.myId ?? ''} variant="self" size={76} /></div>
                <div class="dcv-empty-title">{$tt('ui.main.pick')}</div>
                <div class="dcv-empty-desc">{$tt('ui.main.desc')}</div>
                <span class="dcv-empty-hint"><Icon name="key-round" size={13} /> {$tt('ui.main.live', { n: chat.onlinePeers.size })}</span>
            </div>
        </div>
    {:else}
        <ThreadHeader />

        {#if view.chatSearchOpen}
            {@const t = chat.threadRows(view.chatSearchOpen, view.chatQuery, view.shownCount)}
            <div class="dcv-search-bar">
                <Icon name="search" size={14} />
                <!-- svelte-ignore a11y_autofocus -->
                <input placeholder={$tt('ui.main.search')} bind:value={view.chatQuery} autofocus />
                {#if view.chatQuery.trim()}<span class="dcv-search-count">{$tt('ui.main.results', { n: t.matchCount })}</span>{/if}
            </div>
        {/if}

        <MessageList />

        {#if !view.atBottom && chat.messages.length > 0}
            <button class="dcv-fab" title={$tt('ui.main.latest')} aria-label={$tt('ui.main.latest')} on:click={view.jumpToBottom}>
                <Icon name="chevron-down" />
            </button>
        {/if}

        {#if chat.selected.kind === 'group' && chat.selected.group?.inactive}
            <div class="dcv-context-bar is-edit dcv-left-bar">
                <Icon name="circle-alert" size={14} />
                <span>Kamu bukan anggota grup ini lagi. Riwayatnya masih bisa dibaca.</span>
            </div>
        {:else}
            <Composer />
        {/if}
    {/if}

    {#if view.call}
        <CallPanel t={tt} p2p={svc} peer={view.call.peer} peerName={chat.senderName(view.call.peer)} mode={view.call.mode} offer={view.call.offer} kind={view.call.kind} onClose={view.endCall} onRemoteStream={view.setRemoteStream} minimized={view.callMinimized} onMinimize={view.minimizeCall} onExpand={view.expandCall} />
    {/if}

    {#if view.viewer}
        <MediaViewer items={view.viewer.items} index={view.viewer.index} onClose={view.closeViewer} />
    {/if}
</section>
