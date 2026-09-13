<script>
    // ComposeDialog — alur "Obrolan baru": pilih kontak (chat langsung), buat grup (2 langkah:
    // anggota → nama), atau tambah kontak baru. Dirender via ctx.ui.dialog({ chrome:false }) —
    // frame+header diatur sendiri. Dapat store lewat props (context useDchat tak sampai ke portal).
    import { Button, Input, Icon, Muted, List, Row } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';
    import jsQR from 'jsqr';
    import { shortId } from '../lib/format.js';

    export let chat;        // facade (read: contacts, convList)
    export let contacts;    // store contacts (startDirect)
    export let view;
    export let toast = () => {};
    export let close = () => {};

    let step = 'root'; // 'root' | 'addContact' | 'group-members' | 'group-name'
    let query = '';
    let picked = new Set();
    let groupTitle = '';
    let qrFileInput;
    let qrDecoding = false;
    let qrError = '';

    $: filteredContacts = query.trim()
        ? chat.contacts.filter((c) => (c.name || c.endpoint_id).toLowerCase().includes(query.trim().toLowerCase()))
        : chat.contacts;

    async function openContact(c) {
        let conv = chat.convList.find((x) => x.cid === c.endpoint_id);
        if (!conv) conv = await contacts.startDirect(c.endpoint_id);
        if (conv) await view.selectConversation(conv);
        close();
    }

    function goAddContact() {
        step = 'addContact';
        view.loadNearby();
    }

    function goGroupMembers() {
        if (chat.contacts.length === 0) {
            toast({ message: 'Tambah kontak dulu sebelum bikin grup', variant: 'warn' });
            return;
        }
        picked = new Set();
        query = '';
        step = 'group-members';
    }

    function toggleMember(id) {
        const next = new Set(picked);
        next.has(id) ? next.delete(id) : next.add(id);
        picked = next;
    }

    function goGroupName() {
        if (picked.size === 0) return;
        groupTitle = '';
        step = 'group-name';
    }

    async function submitGroup() {
        const title = groupTitle.trim();
        if (!title) return;
        await view.createGroup({ title, members: [...picked] });
        close();
    }

    async function submitAddContact() {
        const ok = await view.addContact();
        if (ok) close();
    }

    async function decodeQrImage(file) {
        if (!file) return;
        qrError = '';
        qrDecoding = true;
        try {
            const bitmap = await createImageBitmap(file);
            const canvas = document.createElement('canvas');
            canvas.width = bitmap.width;
            canvas.height = bitmap.height;
            const ctx = canvas.getContext('2d');
            ctx.drawImage(bitmap, 0, 0);
            const imgData = ctx.getImageData(0, 0, canvas.width, canvas.height);
            const code = jsQR(imgData.data, imgData.width, imgData.height);
            if (!code) { qrError = 'QR tak terbaca dari gambar.'; return; }
            let payload;
            try { payload = JSON.parse(code.data); } catch (_) { payload = null; }
            if (!payload?.endpoint_id || !payload?.nonce) {
                qrError = 'Bukan QR kontak DLabsOS (atau QR lama, generate ulang di sisi pengirim).';
                return;
            }
            const ok = await view.addFromQr(payload);
            if (ok) close();
            else qrError = view.addError || 'Gagal menambah kontak dari QR.';
        }
        catch (_) { qrError = 'Gagal membaca gambar.'; }
        finally { qrDecoding = false; }
    }
    function onQrFile(e) {
        const file = e.target.files?.[0];
        e.target.value = '';
        decodeQrImage(file);
    }
    function onQrPaste(e) {
        const item = [...(e.clipboardData?.items || [])].find((i) => i.type.startsWith('image/'));
        if (item) decodeQrImage(item.getAsFile());
    }

    function back() {
        step = step === 'group-name' ? 'group-members' : 'root';
    }
</script>

<div class="dlabsos-dialog-frame cd-frame">
    <div class="cd-header">
        {#if step !== 'root'}
            <button class="cd-icon-btn" type="button" aria-label="Kembali" on:click={back}>
                <Icon name="chevron-left" size={18} />
            </button>
        {/if}
        <span class="cd-title">
            {#if step === 'root'}Obrolan baru
            {:else if step === 'addContact'}Tambah kontak
            {:else if step === 'group-members'}Anggota grup ({picked.size})
            {:else}Grup baru{/if}
        </span>
        {#if step === 'group-members'}
            <Button size="sm" variant="primary" disabled={picked.size === 0} on:click={goGroupName}>Lanjut</Button>
        {:else}
            <button class="cd-icon-btn" type="button" aria-label="Tutup" on:click={() => close()}>
                <Icon name="x" size={16} />
            </button>
        {/if}
    </div>

    {#if step === 'root'}
        <Input bind:value={query} placeholder="Cari kontak…" autocomplete="off" />
        <div class="cd-actions">
            <button class="cd-action-row" type="button" on:click={goGroupMembers}>
                <span class="cd-action-icon"><Icon name="users" size={16} /></span>
                Grup baru
            </button>
            <button class="cd-action-row" type="button" on:click={goAddContact}>
                <span class="cd-action-icon"><Icon name="user-plus" size={16} /></span>
                Tambah kontak
            </button>
        </div>
        <div class="cd-list">
            {#if chat.contacts.length === 0}
                <Muted>Belum ada kontak. Tambah kontak dulu.</Muted>
            {:else if filteredContacts.length === 0}
                <Muted>Tidak ada yang cocok.</Muted>
            {:else}
                {#each filteredContacts as c (c.endpoint_id)}
                    <button class="cd-contact" type="button" on:click={() => openContact(c)}>
                        <PeerSigil id={c.endpoint_id} variant="peer" size={32} />
                        <span class="cd-contact-body">
                            <span class="cd-contact-name">{c.name || shortId(c.endpoint_id)}</span>
                            {#if c.name}<Muted>{shortId(c.endpoint_id)}</Muted>{/if}
                        </span>
                    </button>
                {/each}
            {/if}
        </div>
    {:else if step === 'addContact'}
        <div class="cd-add">
            <!-- Langkah ini punya 3 aksi mandiri (ID/handle/direktori) — tiap pasangan
                 field+tombol dibungkus <form> SENDIRI (sibling, bukan nested) supaya Enter
                 di satu field cuma memicu aksinya sendiri, bukan aksi lain di layar yang
                 sama. cd-passthrough = display:contents biar layout .cd-add tak berubah. -->
            <form class="cd-passthrough" on:submit|preventDefault={submitAddContact}>
                <Input bind:value={view.newId} placeholder="Endpoint ID (64 hex)" autocomplete="off" data-autofocus />
                {#if view.addError}<Muted>{view.addError}</Muted>{/if}
                <Button type="submit" size="sm" variant="primary">Tambah</Button>
            </form>

            {#if view.nearbyLoading}
                <Muted>Mencari perangkat di jaringan lokal…</Muted>
            {:else if view.nearby.length}
                <Muted>Ditemukan di jaringan lokal</Muted>
                <List>
                    {#each view.nearby as n (n.endpoint_id)}
                        <Row icon="wifi" title={n.name || shortId(n.endpoint_id)}>
                            <svelte:fragment slot="trailing">
                                <Button size="sm" variant="ghost" on:click={() => view.addFromNearby(n)}>Tambah</Button>
                            </svelte:fragment>
                        </Row>
                    {/each}
                </List>
            {/if}

            <Muted>Scan QR kontak (paste screenshot yang sudah di-crop, atau upload file)</Muted>
            <div class="cd-qr-scan" role="button" tabindex="0" on:paste={onQrPaste}>
                <Icon name="qr-code" size={20} />
                <span>Klik di sini lalu tempel (Ctrl+V) screenshot QR</span>
                <Button size="sm" variant="ghost" on:click={() => qrFileInput.click()}>Atau pilih file…</Button>
                <input bind:this={qrFileInput} type="file" accept="image/*" on:change={onQrFile} hidden />
            </div>
            {#if qrDecoding}<Muted>Membaca QR…</Muted>{/if}
            {#if qrError}<Muted>{qrError}</Muted>{/if}

            <Muted>Cari handle online</Muted>
            <form class="cd-presence-search" on:submit|preventDefault={view.searchHandle}>
                <Input bind:value={view.searchQuery} placeholder="Handle…" autocomplete="off" />
                <Button type="submit" size="sm" variant="ghost"><Icon name="search" /></Button>
            </form>
            {#if view.searchError}<Muted>{view.searchError}</Muted>{/if}
            {#if view.searchResult}
                <List>
                    <Row icon="wifi" title={view.searchResult.handle || shortId(view.searchResult.endpoint_id)}>
                        <svelte:fragment slot="trailing">
                            <Button size="sm" variant="ghost" on:click={view.addFromSearch}>Tambah</Button>
                        </svelte:fragment>
                    </Row>
                </List>
            {/if}

            <Muted>Cari di direktori global</Muted>
            <!-- Enter dulu ad-hoc on:keydown, sekarang implicit submission <form> —
                 satu mekanisme yg sama dengan 2 pasangan field+tombol di atas. -->
            <form class="cd-presence-search" on:submit|preventDefault={view.searchDirectory}>
                <Input bind:value={view.dirQuery} placeholder="Nama / handle / endpoint ID…" autocomplete="off" />
                <Button type="submit" size="sm" variant="ghost"><Icon name="search" /></Button>
            </form>
            {#if view.dirLoading}
                <Muted>Mencari…</Muted>
            {:else if view.dirSearched && !view.dirResults.length}
                <Muted>Tak ada yang cocok di direktori global.</Muted>
            {:else if view.dirResults.length}
                <List>
                    {#each view.dirResults as d (d.endpoint_id)}
                        <Row icon="globe" title={d.nickname || shortId(d.endpoint_id)}>
                            <svelte:fragment slot="trailing">
                                <Button size="sm" variant="ghost" on:click={() => view.addFromDirectory(d)}>Tambah</Button>
                            </svelte:fragment>
                        </Row>
                    {/each}
                </List>
            {/if}
        </div>
    {:else if step === 'group-members'}
        <Input bind:value={query} placeholder="Cari kontak…" autocomplete="off" />
        <div class="cd-list">
            {#each filteredContacts as c (c.endpoint_id)}
                <label class="cd-member-row" class:on={picked.has(c.endpoint_id)}>
                    <input type="checkbox" checked={picked.has(c.endpoint_id)} on:change={() => toggleMember(c.endpoint_id)} />
                    <PeerSigil id={c.endpoint_id} variant="peer" size={32} />
                    <span class="cd-contact-body">
                        <span class="cd-contact-name">{c.name || shortId(c.endpoint_id)}</span>
                        <Muted>{shortId(c.endpoint_id)}</Muted>
                    </span>
                </label>
            {/each}
        </div>
    {:else}
        <form class="cd-group-name" on:submit|preventDefault={submitGroup}>
            <Input bind:value={groupTitle} placeholder="Nama grup" autocomplete="off" data-autofocus />
            <Button type="submit" variant="primary" disabled={!groupTitle.trim()}>Buat grup</Button>
        </form>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .cd-frame {
            width: 22rem; max-height: 32rem; display: flex; flex-direction: column;
            gap: var(--dlabsos-space-2); padding: var(--dlabsos-space-4);
            background: var(--dlabsos-panel-bg); border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-lg); box-shadow: var(--dlabsos-shadow-lg); overflow: hidden;
        }
        .cd-header { display: flex; align-items: center; gap: var(--dlabsos-space-2); }
        .cd-title { flex: 1; font-weight: 700; font-size: 1rem; }
        .cd-icon-btn {
            border: none; background: transparent; color: var(--dlabsos-text-muted); cursor: pointer;
            display: grid; place-items: center; padding: 0.25rem; border-radius: var(--dlabsos-radius-full);
        }
        .cd-icon-btn:hover { background: var(--dlabsos-surface-soft); color: var(--dlabsos-text); }
        .cd-actions { display: flex; flex-direction: column; gap: 2px; }
        .cd-action-row, .cd-contact, .cd-member-row {
            display: flex; align-items: center; gap: var(--dlabsos-space-2); width: 100%;
            padding: var(--dlabsos-space-2); border: none; background: transparent;
            border-radius: var(--dlabsos-radius-md); cursor: pointer; text-align: left; color: inherit;
        }
        .cd-action-row:hover, .cd-contact:hover, .cd-member-row:hover { background: var(--dlabsos-surface-soft); }
        .cd-action-icon {
            width: 32px; height: 32px; flex-shrink: 0; display: grid; place-items: center;
            border-radius: var(--dlabsos-radius-full); background: rgb(var(--dlabsos-blue-rgb) / 0.18); color: var(--dlabsos-blue);
        }
        .cd-list { display: flex; flex-direction: column; gap: 2px; overflow-y: auto; min-height: 0; }
        .cd-contact-body { display: flex; flex-direction: column; gap: 0; min-width: 0; }
        .cd-contact-name { font-weight: 600; }
        .cd-member-row.on { background: rgb(var(--dlabsos-blue-rgb) / 0.1); }
        .cd-add { display: flex; flex-direction: column; align-items: stretch; gap: var(--dlabsos-space-2); overflow-y: auto; }
        /* Form pembungkus pasangan field+tombol "Endpoint ID / Tambah" — display:contents
           bikin <form> boxless, anaknya jadi flex item LANGSUNG di .cd-add (layout persis
           sebelum ada <form>), tanpa perlu duplikasi style flex-column & gap. */
        .cd-passthrough { display: contents; }
        .cd-presence-search { margin: 0; display: flex; gap: var(--dlabsos-space-2); align-items: stretch; }
        .cd-presence-search :global(input) { flex: 1; }
        .cd-qr-scan {
            display: flex; flex-direction: column; align-items: center; gap: var(--dlabsos-space-2);
            padding: var(--dlabsos-space-4); border: 1px dashed var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md); color: var(--dlabsos-text-muted); text-align: center; cursor: text;
        }
        .cd-group-name { margin: 0; display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
    }
</style>
