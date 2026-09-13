<script>
    // Rail: header NODE-DIRI (sigil-diri + nickname + endpoint id + peers live) → identitas kita
    // sebagai node di mesh, bukan judul "Percakapan" ala WA. Lalu cari + filter segmented + daftar
    // thread editorial (sigil + node-dot reachability). convRow = snippet reaktif (baca chat.* saat
    // render). Fitur arsip/favorit DIBUANG di v2.
    import { Button, Input, Icon, Muted } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';
    import { fmtRelative } from '../lib/time.js';
    import { shortId } from '../lib/format.js';
    import { useDchat } from '../context.js';

    const { chat, view } = useDchat();

    // Reachability → kelas node-dot aurora. `no_key` sengaja jatuh ke 'off': kirim mustahil
    // sampai enc_pubkey peer ter-sync, jadi titik hijau di situ akan berbohong.
    function nodeState(st) {
        if (st === 'auto_live' || st === 'connected') return 'live';
        if (st === 'auto_idle') return 'idle';
        return 'off';
    }
    const NODE_TITLE = {
        no_key: 'Belum bisa kirim — kunci peer belum sinkron',
        auto_live: 'Auto-connect · live',
        connected: 'Terlihat daring',
        auto_idle: 'Menyambung…',
        offline: 'Luring',
    };
</script>

<aside class="dcv-rail">
    <header class="dcv-self">
        <PeerSigil id={chat.myId ?? ''} variant="self" size={38} />
        <div class="dcv-self-id">
            <button class="dcv-self-name" on:click={view.copyId} title="Salin endpoint ID kamu">
                <span>{chat.nickname || 'Node kamu'}</span>
                <Icon name="copy" size={13} />
            </button>
            <div class="dcv-self-sub">
                <span class="dcv-self-hex" title={chat.myId ?? ''}>{shortId(chat.myId) || '········'}</span>
                <span class="dcv-self-live" title="Peer terhubung sekarang">{chat.onlinePeers.size} live</span>
            </div>
        </div>
        <div class="dcv-self-actions">
            <Button size="sm" variant="ghost" on:click={view.openPeerMap} title="Peer Map">
                <Icon name="share-2" size={16} />
            </Button>
            <Button size="sm" variant="ghost" on:click={view.openComposeDialog} title="Obrolan baru">
                <Icon name="square-pen" size={16} />
            </Button>
            <Button size="sm" variant="ghost" on:click={view.openSettingsDialog} title="Pengaturan">
                <Icon name="settings" size={16} />
            </Button>
        </div>
    </header>

    {#if chat.convList.length > 0}
        {@const counts = chat.tabCounts()}
        <div class="dcv-railtools">
            <Input bind:value={view.search} placeholder="Cari peer atau percakapan…" />
            <div class="dcv-seg" role="tablist">
                <button class="dcv-seg-btn" class:active={view.filterTab === 'all'} role="tab" aria-selected={view.filterTab === 'all'} on:click={() => (view.filterTab = 'all')}>Semua</button>
                <button class="dcv-seg-btn" class:active={view.filterTab === 'unread'} role="tab" aria-selected={view.filterTab === 'unread'} on:click={() => (view.filterTab = 'unread')}>
                    Belum{#if counts.unread}<span class="dcv-seg-count">{counts.unread}</span>{/if}
                </button>
                <button class="dcv-seg-btn" class:active={view.filterTab === 'groups'} role="tab" aria-selected={view.filterTab === 'groups'} on:click={() => (view.filterTab = 'groups')}>
                    Grup{#if counts.groups}<span class="dcv-seg-count">{counts.groups}</span>{/if}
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
                <PeerSigil id={conv.topic} variant="group" size={40} />
            {:else}
                <PeerSigil id={conv.peer} variant="peer" size={40} />
            {/if}
            <div class="dcv-row-body">
                <div class="dcv-row-top">
                    <span class="dcv-row-name" class:unread={meta?.unread}>{conv.title}</span>
                    <span class="dcv-row-time">
                        {#if f.muted}<Icon name="bell-off" size={11} />{/if}
                        {#if meta?.ts}{fmtRelative(meta.ts)}{/if}
                    </span>
                </div>
                <div class="dcv-row-sub">
                    <span class="dcv-row-preview">
                        {#if conv.kind === 'direct'}
                            {@const st = chat.contactStatus(conv.peer)}
                            <span class="dcv-node {nodeState(st)}" title={NODE_TITLE[st] || NODE_TITLE.offline}></span>
                        {/if}
                        <span class="dcv-row-preview-text">
                            {#if meta?.text}{meta.author === chat.myId ? '→ ' : (conv.kind === 'group' ? chat.senderName(meta.author) + ': ' : '')}{view.decodeMentions(meta.text)}{:else if conv.kind === 'group'}{conv.members.length} node{/if}
                        </span>
                    </span>
                    <span class="dcv-row-badges">
                        {#if meta?.mentioned && !f.muted}<span class="dcv-mention-badge" title="Kamu disebut">@</span>{/if}
                        {#if meta?.unread && !f.muted}<span class="dcv-unread">{meta.unread > 99 ? '99+' : meta.unread}</span>{/if}
                    </span>
                </div>
            </div>
            <div class="dcv-row-actions">
                {#if conv.kind === 'direct'}
                    <button class="dcv-row-act" title="Ganti nama kontak" aria-label="Ganti nama kontak" on:click={(e) => { e.stopPropagation(); view.openRenameContactDialog(conv); }}>
                        <Icon name="pencil" size={13} />
                    </button>
                {/if}
                <button class="dcv-row-act" title={f.muted ? 'Bunyikan' : 'Bisukan'} aria-label="Bisukan" on:click={(e) => view.toggleMute(conv, e)}>
                    <Icon name="bell-off" size={13} />
                </button>
                <button class="dcv-row-act danger" title={conv.kind === 'group' ? 'Hapus grup' : 'Hapus kontak'} aria-label="Hapus" on:click={(e) => view.removeConv(conv, e)}>
                    <Icon name="x" size={13} />
                </button>
            </div>
        </div>
    {/snippet}

    <div class="dcv-threads">
        {#if chat.convList.length === 0}
            <div class="dcv-threads-empty"><Muted>Belum ada percakapan. Tambah kontak atau buat grup.</Muted></div>
        {:else}
            {@const list = chat.filterConversations(view.search, view.filterTab)}
            {#if list.length === 0}
                <div class="dcv-threads-empty"><Muted>Tidak ada yang cocok.</Muted></div>
            {:else}
                {#each list as conv (conv.id)}
                    {@render convRow(conv)}
                {/each}
            {/if}
        {/if}
    </div>
</aside>
