<script>
    // Conversation header: sigil + name + LINK-STATE strip (you ⇢ peer · reachability · 🔒) in mono; the wire "draws" when a thread opens (keyed per peer).
    import { Button, Icon } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';
    import SendPackageButton from './SendPackageButton.svelte';
    import { shortId } from '../lib/format.js';
    import { useDchat } from '../context.js';
    import { callSupportReason } from '../lib/media.js';
    import { scopedT } from '@dlabsos/i18n';
    const t = scopedT('dchat');

    const { chat, view } = useDchat();

    // Reason (if any) why a call is impossible in this env; non-empty = disable + tooltip.
    const voiceReason = callSupportReason('voice', $t);
    const cameraReason = callSupportReason('camera', $t);
    const screenReason = callSupportReason('screen', $t);

    // Group member list is closed by default: the header is narrow and the list is only needed to remove/inspect members.
    let membersOpen = false;

    // Members OTHER than self; leaving yourself is not this operation (that is "leave & delete group" in the conversation list).
    const otherMembers = (sel) => (sel.members || []).filter((id) => id !== chat.myId);

    // Reachability → { cls, label } for the link-state strip.
    function linkState(sel) {
        if (sel.kind === 'group') return { cls: 'live', label: $t('ui.thread.nodes', { n: sel.members.length }), peer: $t('ui.thread.meshGroup'), lock: false };
        const st = chat.contactStatus(sel.peer);
        // The label is never stronger than its evidence. `auto_live` rests on a real keepalive pong → "connected";
        // `connected` only derives from NeighborUp/Down, which can go stale → "seen online", not a promise.
        // `no_key` = sending impossible (peer enc_pubkey not synced) and the padlock is REMOVED: the end-to-end encryption it claims cannot form yet.
        const map = {
            no_key: { cls: 'off', label: $t('ui.thread.noKey'), lock: false },
            auto_live: { cls: 'live', label: $t('ui.thread.autoLive'), lock: true },
            connected: { cls: 'live', label: $t('ui.thread.seen'), lock: true },
            auto_idle: { cls: 'idle', label: $t('ui.thread.connecting'), lock: true },
            offline: { cls: 'off', label: $t('ui.thread.offline'), lock: true },
        };
        return { ...(map[st] || map.offline), peer: shortId(sel.peer) };
    }
</script>

<header class="dcv-head">
    {#if chat.selected.kind === 'group'}
        <PeerSigil id={chat.selected.topic} variant="group" size={40} />
    {:else}
        <PeerSigil id={chat.selected.peer} variant="peer" size={40} />
    {/if}
    <div class="dcv-head-id">
        <div class="dcv-head-name">{chat.selected.title}</div>
        {#key chat.selected.id}
            {@const ls = linkState(chat.selected)}
            <div class="dcv-head-link {ls.cls}">
                <span class="dcv-wire"></span>
                <span>{$t('ui.thread.you')}</span>
                <Icon name="chevron-right" size={11} />
                <span class="dcv-head-peer">{ls.peer}</span>
                <span class="sep">·</span>
                <span class="dcv-link-label">{ls.label}</span>
                {#if ls.lock}
                    <span class="sep">·</span>
                    <span class="dcv-lock" title={$t('ui.thread.e2e')}><Icon name="lock" size={11} /></span>
                {/if}
            </div>
        {/key}
    </div>
    <div class="dcv-head-actions">
        <Button size="sm" variant="ghost" title={$t('ui.thread.search')} on:click={view.toggleChatSearch}>
            <Icon name={view.chatSearchOpen ? 'x' : 'search'} />
        </Button>
        {#if chat.selected.kind === 'direct'}
            <Button size="sm" variant="ghost" title={voiceReason || $t('ui.thread.voice')} on:click={() => view.startCall('voice')} disabled={!!view.call || !!voiceReason}>
                <Icon name="phone" />
            </Button>
            <Button size="sm" variant="ghost" title={cameraReason || $t('ui.thread.video')} on:click={() => view.startCall('camera')} disabled={!!view.call || !!cameraReason}>
                <Icon name="video" />
            </Button>
            <Button size="sm" variant="ghost" title={screenReason || $t('ui.thread.screen')} on:click={() => view.startCall('screen')} disabled={!!view.call || !!screenReason}>
                <Icon name="monitor-up" />
            </Button>
            <SendPackageButton peerEndpointId={chat.selected.peer} />
        {:else if chat.selected.kind === 'group'}
            <Button size="sm" variant="ghost" title={membersOpen ? $t('ui.thread.closeMembers') : $t('ui.thread.members')} on:click={() => (membersOpen = !membersOpen)}>
                <Icon name="users" />
            </Button>
            <Button size="sm" variant="ghost" title={$t('ui.thread.reinvite')} on:click={() => view.inviteToGroup(chat.selected.group)}>
                <Icon name="user-plus" />
            </Button>
        {/if}
    </div>
</header>

{#if membersOpen && chat.selected.kind === 'group'}
    <div class="dcv-members">
        {#each otherMembers(chat.selected) as id (id)}
            <div class="dcv-member">
                <PeerSigil {id} variant="peer" size={22} />
                <span class="dcv-member-name">{chat.senderName(id)}</span>
                <span class="dcv-member-id">{shortId(id)}</span>
                <Button size="sm" variant="ghost" title={$t('ui.thread.remove')}
                    on:click={() => view.removeGroupMember(chat.selected.group, id)}>
                    <Icon name="user-minus" />
                </Button>
            </div>
        {:else}
            <div class="dcv-member dcv-member-empty">{$t('ui.thread.noOthers')}</div>
        {/each}
    </div>
{/if}
