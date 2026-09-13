<script>
    // SettingsDialog (v2, RAMPING) — shell 2 kolom. Hanya kategori yang benar-benar didukung
    // model P2P: Profil, Akun, Privasi, Notifikasi, Tentang. Fitur Favorit/Pesan Tersimpan/
    // Ekspor/Arsip/Tampilan/Penyimpanan legacy DIBUANG. chrome:false, portal (props, bukan context).
    import { Button, Icon, Muted, Input, Toggle } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';
    import QRCode from 'qrcode';
    import { onMount } from 'svelte';
    import { shortId } from '../lib/format.js';

    export let chat;           // facade (myId, convList)
    export let identity;       // store identity (nickname, delegate, QR nonce)
    export let conversations;  // store conversations (toggleMute)
    export let view;           // copyId
    export let close = () => {};

    const NAV = [
        { key: 'profile', label: 'Profil', icon: 'user' },
        { key: 'account', label: 'Akun', icon: 'key-round' },
        { key: 'privacy', label: 'Privasi', icon: 'shield-check' },
        { key: 'notifications', label: 'Notifikasi', icon: 'bell-ring' },
        { key: 'about', label: 'Tentang', icon: 'circle-help' },
    ];

    let section = 'profile';
    let qrSvg = '';
    let nicknameInput = identity.nickname;
    let nicknameEdited = false;
    let savingNickname = false;

    async function saveNickname() {
        const val = nicknameInput.trim();
        if (!val || val === identity.nickname) return;
        savingNickname = true;
        try { await identity.updateNickname(val); nicknameEdited = false; }
        finally { savingNickname = false; }
    }

    onMount(() => { if (chat.myId) generateQr(chat.myId); });
    $: if (chat.myId && !qrSvg) generateQr(chat.myId);
    // QR encode {endpoint_id, nonce} — nonce singkat-umur (2 menit) dari daemon, diverifikasi
    // P2P real-time oleh sisi yang scan. Bikin QR bukti "baru saja lihat layar orang ini".
    async function generateQr(id) {
        try {
            const { nonce } = await identity.issueQrNonce();
            qrSvg = await QRCode.toString(JSON.stringify({ endpoint_id: id, nonce }), { type: 'svg', margin: 0, width: 160 });
        }
        catch (_) { qrSvg = ''; }
    }

    function muteAll() {
        for (const c of chat.convList) if (!c.muted) conversations.toggleMute(c);
    }
    function unmuteAll() {
        for (const c of chat.convList) if (c.muted) conversations.toggleMute(c);
    }
</script>

<div class="dlabsos-dialog-frame sd-frame">
    <nav class="sd-nav">
        <div class="sd-nav-head">
            <span class="sd-nav-title">Pengaturan</span>
            <button class="sd-icon-btn" type="button" aria-label="Tutup" on:click={() => close()}>
                <Icon name="x" size={16} />
            </button>
        </div>
        <button class="sd-identity" type="button" on:click={() => (section = 'profile')}>
            <PeerSigil id={chat.myId ?? ''} variant="self" size={32} />
            <span class="sd-identity-body">
                <span class="sd-identity-name">{identity.nickname || 'Kamu'}</span>
            </span>
        </button>
        <div class="sd-nav-list">
            {#each NAV as n (n.key)}
                <button class="sd-nav-item" class:active={section === n.key} type="button" on:click={() => (section = n.key)}>
                    <Icon name={n.icon} size={15} />
                    <span class="sd-nav-label">{n.label}</span>
                </button>
            {/each}
        </div>
    </nav>

    <div class="sd-content">
        {#if section === 'profile'}
            <h3 class="sd-title">Profil</h3>
            <div class="sd-profile">
                <PeerSigil id={chat.myId ?? ''} variant="self" size={72} />
                <span class="sd-profile-nickname">{identity.nickname || '—'}</span>
                {#if qrSvg}
                    <div class="sd-qr">{@html qrSvg}</div>
                    <Muted>QR berlaku 2 menit sejak dibuat — refresh kalau kedaluwarsa.</Muted>
                    <Button size="sm" variant="ghost" on:click={() => generateQr(chat.myId)}>
                        <Icon name="rotate-cw" size={14} /> Refresh QR
                    </Button>
                {/if}
                <div class="sd-block">
                    <span class="sd-label">Endpoint ID</span>
                    <div class="sd-id-row">
                        <code class="sd-ticket" title={chat.myId}>{shortId(chat.myId)}</code>
                        <Button size="sm" variant="ghost" on:click={view.copyId}><Icon name="copy" size={14} /> Salin</Button>
                    </div>
                    <Muted>Bagikan ID ini agar orang lain bisa menambahmu.</Muted>
                </div>
            </div>

        {:else if section === 'account'}
            <h3 class="sd-title">Akun</h3>
            <div class="sd-block">
                <span class="sd-label">Nickname</span>
                <!-- Dialog ini chrome:false (bare, tanpa formShell Modal core) — form
                     dibuat sendiri di sini biar Enter di field nickname langsung Simpan. -->
                <form class="sd-id-row" on:submit|preventDefault={saveNickname}>
                    <Input bind:value={nicknameInput} on:input={() => (nicknameEdited = true)} maxlength={60} placeholder="Nickname" data-autofocus />
                    <Button type="submit" size="sm" variant="primary" disabled={savingNickname || !nicknameInput.trim() || nicknameInput.trim() === identity.nickname}>
                        {savingNickname ? 'Menyimpan…' : 'Simpan'}
                    </Button>
                </form>
                <Muted>Nickname inilah yang dilihat kontak baru & terdaftar di direktori presence — sengaja terpisah dari nama tampilan desktop (yang tetap lokal, tak pernah dikirim ke jaringan).</Muted>
            </div>
            <div class="sd-block">
                <span class="sd-label">Endpoint ID (penuh)</span>
                <div class="sd-id-row">
                    <code class="sd-ticket sd-ticket-full" title={chat.myId}>{chat.myId}</code>
                    <Button size="sm" variant="ghost" on:click={view.copyId}><Icon name="copy" size={14} /> Salin</Button>
                </div>
            </div>
            <Muted>Identitas ini adalah keypair kriptografi lokal — tak ada akun/nomor telepon di P2P DChat.</Muted>

        {:else if section === 'privacy'}
            <h3 class="sd-title">Privasi</h3>
            <Muted>
                Koneksi antar peer langsung (P2P) lewat iroh, terenkripsi transport (QUIC/TLS),
                tanpa server pusat yang menyimpan pesanmu. Saat lawan bicara tak terhubung, pesan
                dititip sementara ke relay komunitas dalam bentuk terenkripsi ECDH X25519 — hanya
                penerima yang bisa membukanya.
            </Muted>
            <div class="sd-block">
                <Toggle
                    checked={identity.delegateEnabled}
                    label="Biarkan asistenku membalas saat aku tak ada"
                    on:change={(e) => identity.updateDelegateEnabled(e.target.checked)}
                />
                <Muted>
                    Kalau aktif dan layarmu terkunci/lama tak dipakai, asisten AI-mu boleh membalas
                    pesan DChat masuk atas namamu di percakapan yang sama — balasannya ditandai jelas
                    ke lawan bicara sebagai balasan otomatis, bukan dari kamu langsung.
                </Muted>
            </div>

        {:else if section === 'notifications'}
            <h3 class="sd-title">Notifikasi</h3>
            <Muted>{chat.convList.filter((c) => c.muted).length} dari {chat.convList.length} percakapan sedang dibisukan.</Muted>
            <div class="sd-actions-row">
                <Button size="sm" variant="ghost" on:click={muteAll}><Icon name="bell-off" size={14} /> Bisukan semua</Button>
                <Button size="sm" variant="ghost" on:click={unmuteAll}><Icon name="bell-ring" size={14} /> Bunyikan semua</Button>
            </div>

        {:else}
            <h3 class="sd-title">Tentang</h3>
            <Muted>
                DChat adalah chat P2P DLabsOS — tanpa server pusat, langsung peer-ke-peer lewat iroh.
                Tambah kontak lewat ikon pensil di sidebar (ID/nearby LAN/cari handle), atau bagikan
                Endpoint ID/kode QR dari menu Profil supaya orang lain bisa menambahkanmu.
            </Muted>
        {/if}
    </div>
</div>

<style>
    @layer dlabsos.components {
        .sd-frame {
            width: 34rem; height: 26rem; display: flex; overflow: hidden;
            background: var(--dlabsos-panel-bg); border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-lg); box-shadow: var(--dlabsos-shadow-lg);
        }
        .sd-nav {
            width: 12rem; flex-shrink: 0; display: flex; flex-direction: column; gap: var(--dlabsos-space-2);
            padding: var(--dlabsos-space-3); border-right: 1px solid var(--dlabsos-surface-border); overflow-y: auto;
        }
        .sd-nav-head { display: flex; align-items: center; justify-content: space-between; }
        .sd-nav-title { font-weight: 700; font-size: 1.05rem; }
        .sd-icon-btn {
            border: none; background: transparent; color: var(--dlabsos-text-muted); cursor: pointer;
            display: grid; place-items: center; padding: 0.25rem; border-radius: var(--dlabsos-radius-full);
        }
        .sd-icon-btn:hover { background: var(--dlabsos-surface-soft); color: var(--dlabsos-text); }
        .sd-identity {
            display: flex; align-items: center; gap: var(--dlabsos-space-2); width: 100%; border: none;
            background: transparent; padding: var(--dlabsos-space-2); border-radius: var(--dlabsos-radius-md);
            cursor: pointer; text-align: left; color: inherit;
        }
        .sd-identity:hover { background: var(--dlabsos-surface-soft); }
        .sd-identity-body { display: flex; flex-direction: column; min-width: 0; }
        .sd-identity-name { font-weight: 600; }
        .sd-nav-list { display: flex; flex-direction: column; gap: 1px; overflow-y: auto; }
        .sd-nav-item {
            display: flex; align-items: center; gap: var(--dlabsos-space-2); width: 100%; border: none;
            background: transparent; padding: 0.4rem var(--dlabsos-space-2); border-radius: var(--dlabsos-radius-md);
            cursor: pointer; text-align: left; color: var(--dlabsos-text-muted); font-size: 0.85rem;
        }
        .sd-nav-item:hover { background: var(--dlabsos-surface-soft); color: var(--dlabsos-text); }
        .sd-nav-item.active { background: rgb(var(--dlabsos-blue-rgb) / 0.15); color: var(--dlabsos-blue); font-weight: 600; }
        .sd-nav-label { flex: 1; }
        .sd-content { flex: 1; padding: var(--dlabsos-space-4); overflow-y: auto; display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .sd-title { margin: 0; font-size: 1.1rem; font-weight: 700; }
        .sd-profile { display: flex; flex-direction: column; align-items: center; gap: var(--dlabsos-space-2); text-align: center; }
        .sd-profile-nickname { font-size: 1.05rem; font-weight: 700; }
        /* #fff = latar QR wajib putih agar terbaca scanner (bukan theme-aware) — disengaja. */
        .sd-qr { padding: var(--dlabsos-space-2); background: #fff; border-radius: var(--dlabsos-radius-md); }
        .sd-block { display: flex; flex-direction: column; align-items: flex-start; gap: var(--dlabsos-space-1); width: 100%; }
        .sd-label { font-size: 0.75rem; font-weight: 700; color: var(--dlabsos-text-muted); text-transform: uppercase; }
        .sd-id-row { margin: 0; display: flex; align-items: center; gap: var(--dlabsos-space-2); width: 100%; }
        .sd-ticket {
            font-family: monospace; font-size: 0.85rem; flex: 1; padding: 0.3rem 0.5rem;
            border-radius: var(--dlabsos-radius-sm); background: var(--dlabsos-surface-soft); overflow-wrap: anywhere;
        }
        .sd-ticket-full { font-size: 0.75rem; }
        .sd-actions-row { display: flex; gap: var(--dlabsos-space-2); }
    }
</style>
