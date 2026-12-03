<script>
    // Rail: own-node header (own sigil + nickname + endpoint id + live peers), then search +
    // segmented filter + thread list (sigil + reachability node-dot). convRow = reactive snippet
    // (reads chat.* at render).
    import { Button, Input, Icon, Muted } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';
    import GroupAvatar from './GroupAvatar.svelte';
    import { fmtRelative } from '../lib/time.js';
    import { shortId } from '../lib/format.js';
    import { useDchat } from '../context.js';
    import { scopedT, locale } from '@dlabsos/i18n';
    const t = scopedT('dchat');

    const { chat, view } = useDchat();

    // Reachability → aurora node-dot class. `no_key` falls to 'off' on purpose: sending is impossible until the peer's enc_pubkey syncs, so a green dot would lie.
    function nodeState(st) {
        if (st === 'auto_live' || st === 'connected') return 'live';
        if (st === 'auto_idle') return 'idle';
        return 'off';
    }
    const NODE_TITLE_KEY = {
        no_key: 'ui.side.noKey',
        auto_live: 'ui.side.autoLive',
        connected: 'ui.side.connected',
        auto_idle: 'ui.side.connecting',
        offline: 'ui.side.offline',
    };
    // No `$:` in this component: it makes Svelte compile every `chat.*` read as untracked, freezing the rail.
    const nodeTitle = (st) => $t(NODE_TITLE_KEY[st] || NODE_TITLE_KEY.offline);
</script>

<aside class="dcv-rail">
    <header class="dcv-self">
        <PeerSigil id={chat.myId ?? ''} variant="self" size={38} />
        <div class="dcv-self-id">
            <button class="dcv-self-name" on:click={view.copyId} title={$t('ui.side.copyId')}>
                <span>{chat.nickname || $t('ui.side.yourNode')}</span>
                <Icon name="copy" size={13} />
            </button>
            <div class="dcv-self-sub">
                <span class="dcv-self-hex" title={chat.myId ?? ''}>{shortId(chat.myId) || '········'}</span>
                <span class="dcv-self-live" title={$t('ui.side.live')}>{chat.onlinePeers.size} live</span>
            </div>
        </div>
        <div class="dcv-self-actions">
            <Button size="sm" variant="ghost" on:click={view.openPeerMap} title={$t('ui.side.peerMap')}>
                <Icon name="share-2" size={16} />
            </Button>
            <Button size="sm" variant="ghost" on:click={view.openComposeDialog} title={$t('ui.side.newChat')}>
                <Icon name="square-pen" size={16} />
            </Button>
            <Button size="sm" variant="ghost" on:click={view.openSettingsDialog} title={$t('ui.side.settings')}>
                <Icon name="settings" size={16} />
            </Button>
        </div>
    </header>

    {#if chat.convList.length > 0}
        {@const counts = chat.tabCounts()}
        <div class="dcv-railtools">
            <Input bind:value={view.search} placeholder={$t('ui.side.search')} />
            <div class="dcv-seg" role="tablist">
                <button class="dcv-seg-btn" class:active={view.filterTab === 'all'} role="tab" aria-selected={view.filterTab === 'all'} on:click={() => (view.filterTab = 'all')}>{$t('ui.side.all')}</button>
                <button class="dcv-seg-btn" class:active={view.filterTab === 'unread'} role="tab" aria-selected={view.filterTab === 'unread'} on:click={() => (view.filterTab = 'unread')}>
                    {$t('ui.side.unread')}{#if counts.unread}<span class="dcv-seg-count">{counts.unread}</span>{/if}
                </button>
                <button class="dcv-seg-btn" class:active={view.filterTab === 'groups'} role="tab" aria-selected={view.filterTab === 'groups'} on:click={() => (view.filterTab = 'groups')}>
                    {$t('ui.side.groups')}{#if counts.groups}<span class="dcv-seg-count">{counts.groups}</span>{/if}
                </button>
            </div>
        </div>
    {/if}

    {#snippet convRow(conv)}
        {@const meta = chat.convMeta[conv.topic]}
        {@const f = chat.convFlags[conv.id] || {}}
        <div
            class="dcv-row"
            class:active={chat.selectedId === conv.id}
            role="button"
            tabindex="0"
            on:click={() => view.selectConversation(conv)}
            on:keydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); view.selectConversation(conv); } }}
        >
            {#if conv.kind === 'group'}
                <GroupAvatar group={conv.group} topic={conv.topic} size={40} />
            {:else}
                <PeerSigil id={conv.peer} variant="peer" size={40} />
            {/if}
            <div class="dcv-row-body">
                <div class="dcv-row-top">
                    <span class="dcv-row-name" class:unread={meta?.unread}>{conv.title}</span>
                    <span class="dcv-row-time">
                        {#if f.muted}<Icon name="bell-off" size={11} />{/if}
                        {#if meta?.ts}{fmtRelative(meta.ts, $t, $locale)}{/if}
                    </span>
                </div>
                <div class="dcv-row-sub">
                    <span class="dcv-row-preview">
                        {#if conv.kind === 'direct'}
                            {@const st = chat.contactStatus(conv.peer)}
                            <span class="dcv-node {nodeState(st)}" title={nodeTitle(st)}></span>
                        {/if}
                        <span class="dcv-row-preview-text">
                            {#if meta?.text}{meta.author === chat.myId ? '→ ' : (conv.kind === 'group' ? chat.senderName(meta.author) + ': ' : '')}{view.decodeMentions(meta.text)}{:else if conv.kind === 'group'}{conv.members.length} node{/if}
                        </span>
                    </span>
                    <span class="dcv-row-badges">
                        {#if meta?.mentioned && !f.muted}<span class="dcv-mention-badge" title={$t('ui.side.mentioned')}>@</span>{/if}
                        {#if meta?.unread && !f.muted}<span class="dcv-unread">{meta.unread > 99 ? '99+' : meta.unread}</span>{/if}
                    </span>
                </div>
            </div>
            <div class="dcv-row-actions">
                {#if conv.kind === 'direct'}
                    <button class="dcv-row-act" title={$t('ui.side.rename')} aria-label={$t('ui.side.rename')} on:click={(e) => { e.stopPropagation(); view.openRenameContactDialog(conv); }}>
                        <Icon name="pencil" size={13} />
                    </button>
                {/if}
                <button class="dcv-row-act" title={f.muted ? $t('ui.side.unmute') : $t('ui.side.mute')} aria-label={$t('ui.side.mute')} on:click={(e) => view.toggleMute(conv, e)}>
                    <Icon name="bell-off" size={13} />
                </button>
                <button class="dcv-row-act danger" title={conv.kind === 'group' ? $t('ui.side.deleteGroup') : $t('ui.side.deleteContact')} aria-label={$t('ui.side.delete')} on:click={(e) => view.removeConv(conv, e)}>
                    <Icon name="x" size={13} />
                </button>
            </div>
        </div>
    {/snippet}

    <div class="dcv-threads">
        {#if chat.convList.length === 0}
            <div class="dcv-threads-empty"><Muted>{$t('ui.side.empty')}</Muted></div>
        {:else}
            {@const list = chat.filterConversations(view.search, view.filterTab)}
            {@const found = chat.searchMessages(view.search)}
            {#if list.length === 0 && found.hits.length === 0}
                <div class="dcv-threads-empty"><Muted>{$t('ui.side.noMatch')}</Muted></div>
            {:else}
                {#each list as conv (conv.id)}
                    {@render convRow(conv)}
                {/each}
            {/if}
            {#if found.hits.length}
                <div class="dcv-search-head">{$t('ui.side.messages')}</div>
                {#each found.hits as h (h.m.id)}
                    <button class="dcv-row dcv-search-hit" type="button" on:click={() => view.openSearchResult(h.conv, view.search)}>
                        {#if h.conv.kind === 'group'}
                            <GroupAvatar group={h.conv.group} topic={h.conv.topic} size={32} />
                        {:else}
                            <PeerSigil id={h.conv.peer} variant="peer" size={32} />
                        {/if}
                        <span class="dcv-row-body">
                            <span class="dcv-row-top">
                                <span class="dcv-row-name">{h.conv.title}</span>
                                <span class="dcv-row-time">{fmtRelative(h.m.sent_at, $t, $locale)}</span>
                            </span>
                            <span class="dcv-row-preview"><span class="dcv-row-preview-text">{chat.senderName(h.m.author)}: {h.snippet}</span></span>
                        </span>
                    </button>
                {/each}
                {#if found.capped}<div class="dcv-search-cap"><Muted>{$t('ui.side.messagesCapped', { n: found.hits.length })}</Muted></div>{/if}
            {/if}
        {/if}
    </div>
</aside>
