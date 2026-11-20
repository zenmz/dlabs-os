<script>
    // Header percakapan: sigil + nama + strip link-state (kamu ⇢ peer · reachability · 🔒) dalam
    // mono. Wire "menggambar" saat thread dibuka (di-key per peer).
    import { Button, Icon } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';
    import GroupAvatar from './GroupAvatar.svelte';
    import SendPackageButton from './SendPackageButton.svelte';
    import { shortId } from '../lib/format.js';
    import { useDchat } from '../context.js';
    import { callSupportReason } from '../lib/media.js';
    import { canManage, isAdminMode } from '../lib/groups.js';
    import { scopedT } from '@dlabsos/i18n';
    const t = scopedT('dchat');

    const { chat, view } = useDchat();

    // Reason (if any) why a call is impossible in this env; non-empty = disable + tooltip.
    const voiceReason = callSupportReason('voice', $t);
    const cameraReason = callSupportReason('camera', $t);
    const screenReason = callSupportReason('screen', $t);

    // Daftar anggota grup tertutup by default karena header ini sempit.
    let membersOpen = false;
    let photoInput;

    function pickPhoto(e) {
        const file = e.currentTarget.files?.[0];
        e.currentTarget.value = '';
        if (file) view.changeGroupPhoto(chat.selected.group, file);
    }

    // Anggota selain diri sendiri; keluar grup punya tombolnya sendiri.
    const otherMembers = (sel) => (sel.members || []).filter((id) => id !== chat.myId);

    // Reachability → { cls, label } for the link-state strip.
    function linkState(sel) {
        if (sel.kind === 'group') return { cls: 'live', label: $t('ui.thread.nodes', { n: sel.members.length }), peer: $t('ui.thread.meshGroup'), lock: false };
        const st = chat.contactStatus(sel.peer);
        // Label tidak boleh lebih kuat dari buktinya. `auto_live` bersandar pada pong keepalive
        // nyata → "tersambung". `connected` cuma turunan NeighborUp/Down yang bisa basi → "terlihat
        // daring". `no_key` = kirim mustahil (enc_pubkey lawan belum sinkron), jadi gembok tidak
        // ditampilkan karena enkripsi ujung-ke-ujungnya belum bisa terbentuk.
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
        <GroupAvatar group={chat.selected.group} topic={chat.selected.topic} size={40} />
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
            {#if canManage(chat.selected.group, chat.myId) && !chat.selected.group?.inactive}
                <Button size="sm" variant="ghost" title="Tambah anggota" on:click={() => view.openAddMembersDialog(chat.selected.group)}>
                    <Icon name="user-plus" />
                </Button>
            {/if}
        {/if}
    </div>
</header>

{#if membersOpen && chat.selected.kind === 'group'}
    {@const g = chat.selected.group}
    {@const adminMode = isAdminMode(g)}
    {@const manage = canManage(g, chat.myId) && !g?.inactive}
    <div class="dcv-members">
        {#if adminMode}
            <div class="dcv-member dcv-member-note">
                {manage ? 'Kamu admin grup ini.' : 'Hanya admin yang bisa menambah atau mengeluarkan anggota.'}
            </div>
        {/if}
        {#each otherMembers(chat.selected) as id (id)}
            {@const admin = adminMode && g.admins.includes(id)}
            <div class="dcv-member">
                <PeerSigil {id} variant="peer" size={22} />
                <span class="dcv-member-name">{chat.senderName(id)}</span>
                {#if admin}<span class="dcv-member-badge">Admin</span>{/if}
                <span class="dcv-member-id">{shortId(id)}</span>
                {#if manage && adminMode}
                    <Button size="sm" variant="ghost" title={admin ? 'Cabut admin' : 'Jadikan admin'}
                        on:click={() => view.setGroupAdmin(g, id, !admin)}>
                        <Icon name={admin ? 'shield-ban' : 'shield-check'} />
                    </Button>
                {/if}
                {#if manage}
                    <Button size="sm" variant="ghost" title="Keluarkan dari grup"
                        on:click={() => view.removeGroupMember(g, id)}>
                        <Icon name="user-minus" />
                    </Button>
                {/if}
            </div>
        {:else}
            <div class="dcv-member dcv-member-empty">{$t('ui.thread.noOthers')}</div>
        {/each}
        {#if manage}
            <button class="dcv-member dcv-member-resend" type="button" on:click={() => view.inviteToGroup(g)}>
                <Icon name="send" size={13} /> Kirim ulang undangan ke semua anggota
            </button>
        {/if}
        {#if !g?.inactive}
            <button class="dcv-member dcv-member-resend" type="button" on:click={() => view.openRenameGroupDialog(g)}>
                <Icon name="pencil" size={13} /> Ganti nama grup
            </button>
            <button class="dcv-member dcv-member-resend" type="button" on:click={() => photoInput?.click()}>
                <Icon name="upload" size={13} /> Ganti foto grup
            </button>
            <input class="dcv-hidden-input" type="file" accept="image/*" bind:this={photoInput} on:change={pickPhoto} />
            <button class="dcv-member dcv-member-resend dcv-member-leave" type="button" on:click={() => view.leaveGroup(g)}>
                <Icon name="user-minus" size={13} /> Keluar dari grup
            </button>
        {/if}
    </div>
{/if}
