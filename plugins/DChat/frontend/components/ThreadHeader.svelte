<script>
    // Header percakapan: sigil + nama + STRIP LINK-STATE (kamu ⇢ peer · reachability · 🔒) dalam
    // mono — koneksi jadi elemen struktural, bukan titik hijau kecil. Wire "menggambar" saat thread
    // dibuka (di-key per peer). Aksi cari/panggil/undang kalem.
    import { Button, Icon } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';
    import SendPackageButton from './SendPackageButton.svelte';
    import { shortId } from '../lib/format.js';
    import { useDchat } from '../context.js';
    import { callSupportReason } from '../lib/media.js';

    const { chat, view } = useDchat();

    // Alasan (kalau ada) kenapa call tak bisa di env ini — non-kosong = disable + tooltip.
    const voiceReason = callSupportReason('voice');
    const cameraReason = callSupportReason('camera');
    const screenReason = callSupportReason('screen');

    // Daftar anggota grup — tertutup by default: header ini sempit, dan daftarnya cuma
    // dibutuhkan saat mau mengeluarkan/memeriksa siapa yang ikut.
    let membersOpen = false;

    // Anggota SELAIN diri sendiri; mengeluarkan diri sendiri bukan operasi ini (itu
    // "keluar & hapus grup" di daftar percakapan).
    const otherMembers = (sel) => (sel.members || []).filter((id) => id !== chat.myId);

    // Reachability → { cls, label } untuk strip link-state.
    function linkState(sel) {
        if (sel.kind === 'group') return { cls: 'live', label: `${sel.members.length} node`, peer: 'grup mesh', lock: false };
        const st = chat.contactStatus(sel.peer);
        // Label sengaja tak lebih kuat dari buktinya. `auto_live` bersandar pada pong
        // keepalive nyata → boleh bilang "tersambung". `connected` cuma turunan
        // NeighborUp/Down yang terbukti bisa basi → "terlihat daring", bukan janji.
        // `no_key` = kirim mustahil (enc_pubkey lawan belum sinkron) — dan gemboknya
        // DICABUT, karena enkripsi ujung-ke-ujung yang diklaimnya justru belum bisa
        // terbentuk. Lihat temuan host-relay-blocked-by-fortiguard-dns.
        const map = {
            no_key: { cls: 'off', label: 'belum bisa kirim · kunci peer belum sinkron', lock: false },
            auto_live: { cls: 'live', label: 'tersambung · auto', lock: true },
            connected: { cls: 'live', label: 'terlihat daring', lock: true },
            auto_idle: { cls: 'idle', label: 'menyambung', lock: true },
            offline: { cls: 'off', label: 'luring', lock: true },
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
                <span>kamu</span>
                <Icon name="chevron-right" size={11} />
                <span class="dcv-head-peer">{ls.peer}</span>
                <span class="sep">·</span>
                <span class="dcv-link-label">{ls.label}</span>
                {#if ls.lock}
                    <span class="sep">·</span>
                    <span class="dcv-lock" title="Terenkripsi ujung-ke-ujung (X25519)"><Icon name="lock" size={11} /></span>
                {/if}
            </div>
        {/key}
    </div>
    <div class="dcv-head-actions">
        <Button size="sm" variant="ghost" title="Cari di percakapan" on:click={view.toggleChatSearch}>
            <Icon name={view.chatSearchOpen ? 'x' : 'search'} />
        </Button>
        {#if chat.selected.kind === 'direct'}
            <Button size="sm" variant="ghost" title={voiceReason || 'Panggilan suara'} on:click={() => view.startCall('voice')} disabled={!!view.call || !!voiceReason}>
                <Icon name="phone" />
            </Button>
            <Button size="sm" variant="ghost" title={cameraReason || 'Panggilan video (beta)'} on:click={() => view.startCall('camera')} disabled={!!view.call || !!cameraReason}>
                <Icon name="video" />
            </Button>
            <Button size="sm" variant="ghost" title={screenReason || 'Bagikan layar (beta)'} on:click={() => view.startCall('screen')} disabled={!!view.call || !!screenReason}>
                <Icon name="monitor-up" />
            </Button>
            <SendPackageButton peerEndpointId={chat.selected.peer} />
        {:else if chat.selected.kind === 'group'}
            <Button size="sm" variant="ghost" title={membersOpen ? 'Tutup daftar anggota' : 'Anggota grup'} on:click={() => (membersOpen = !membersOpen)}>
                <Icon name="users" />
            </Button>
            <Button size="sm" variant="ghost" title="Undang ulang anggota" on:click={() => view.inviteToGroup(chat.selected.group)}>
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
                <Button size="sm" variant="ghost" title="Keluarkan dari grup"
                    on:click={() => view.removeGroupMember(chat.selected.group, id)}>
                    <Icon name="user-minus" />
                </Button>
            </div>
        {:else}
            <div class="dcv-member dcv-member-empty">Belum ada anggota lain di grup ini.</div>
        {/each}
    </div>
{/if}
