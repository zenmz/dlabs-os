<script>
    // RenameContactDialog — override nama lokal (local_name) utk 1 kontak. Hanya berlaku di
    // sisi kita, tak memengaruhi apa yang di-broadcast kontak itu. chrome:false, portal.
    import { Button, Icon, Input, Muted, Toggle } from '@dlabsos/ui';
    import { shortId } from '../lib/format.js';

    export let contacts;   // store contacts (renameContact)
    export let presence;   // store presence (isAutoConnected/toggleAutoConnect)
    export let conv;
    export let close = () => {};

    let value = '';
    let saving = false;
    let autoConnect = presence.isAutoConnected(conv.cid);

    async function save(name) {
        saving = true;
        try { await contacts.renameContact(conv.cid, name); close(); }
        finally { saving = false; }
    }
    async function toggleAutoConnect() {
        autoConnect = !autoConnect;
        await presence.toggleAutoConnect(conv.cid);
    }
</script>

<!-- chrome:false (bare) — form dibuat sendiri biar Enter di field rename langsung Simpan. -->
<form class="dlabsos-dialog-frame rc-frame" on:submit|preventDefault={() => save(value)}>
    <div class="rc-head">
        <span class="rc-title">Ganti nama kontak</span>
        <button class="rc-icon-btn" type="button" aria-label="Tutup" on:click={() => close()}>
            <Icon name="x" size={16} />
        </button>
    </div>
    <Muted>Nama ini hanya terlihat olehmu — tak dikirim ke {conv.title}, dan tak memengaruhi nama yang mereka broadcast.</Muted>
    <!-- data-autofocus="select" — satu mekanisme fokus dgn Modal core (rename = seleksi
         seluruh isi ala rename native), gantikan `autofocus` HTML lama yg terpisah. -->
    <Input bind:value placeholder={conv.title || shortId(conv.cid)} data-autofocus="select" />
    <Toggle checked={autoConnect} label="Auto-connect" on:change={toggleAutoConnect} />
    <Muted>Kontak ini selalu dicoba disambungkan tiap 60 detik, apa pun ukuran direktori — cocok utk kontak yang sering dipakai.</Muted>
    <div class="rc-actions">
        <!-- Hapus override & Simpan itu 2 aksi mandiri dlm 1 form — cuma Simpan (aksi
             utama) yang jadi submit; Hapus override tetap klik-saja (type="button"). -->
        <Button type="button" size="sm" variant="ghost" disabled={saving} on:click={() => save(null)}>Hapus override</Button>
        <Button type="submit" size="sm" variant="primary" disabled={saving || !value.trim()}>
            {saving ? 'Menyimpan…' : 'Simpan'}
        </Button>
    </div>
</form>

<style>
    @layer dlabsos.components {
        .rc-frame {
            /* .rc-frame kini <form> — nol-kan margin bawaan UA (sama pola dgn Modal core). */
            margin: 0;
            width: 22rem; display: flex; flex-direction: column; gap: var(--dlabsos-space-2); padding: var(--dlabsos-space-4);
            background: var(--dlabsos-panel-bg); border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-lg); box-shadow: var(--dlabsos-shadow-lg);
        }
        .rc-head { display: flex; align-items: center; justify-content: space-between; }
        .rc-title { font-weight: 700; font-size: 1rem; }
        .rc-icon-btn {
            border: none; background: transparent; color: var(--dlabsos-text-muted); cursor: pointer;
            display: grid; place-items: center; padding: 0.25rem; border-radius: var(--dlabsos-radius-full);
        }
        .rc-icon-btn:hover { background: var(--dlabsos-surface-soft); color: var(--dlabsos-text); }
        .rc-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); }
    }
</style>
