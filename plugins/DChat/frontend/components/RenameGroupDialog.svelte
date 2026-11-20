<script>
    // Rendered through ctx.ui.dialog, outside the dchat context, so everything it needs arrives as props.
    import { Button, Icon, Input, Muted } from '@dlabsos/ui';

    export let group;
    export let onSubmit = async () => {};
    export let close = () => {};

    let value = group?.title || '';
    let saving = false;

    async function save() {
        if (!value.trim() || saving) return;
        saving = true;
        try { await onSubmit(value.trim()); close(); } finally { saving = false; }
    }
</script>

<form class="dlabsos-dialog-frame rg-frame" on:submit|preventDefault={save}>
    <div class="rg-head">
        <span class="rg-title">Ganti nama grup</span>
        <button class="rg-icon-btn" type="button" aria-label="Tutup" on:click={() => close()}>
            <Icon name="x" size={16} />
        </button>
    </div>
    <Muted>Nama baru terlihat oleh semua anggota.</Muted>
    <Input bind:value maxlength="120" placeholder="Nama grup" data-autofocus="select" />
    <div class="rg-actions">
        <Button type="submit" size="sm" variant="primary" disabled={saving || !value.trim()}>
            {saving ? 'Menyimpan…' : 'Simpan'}
        </Button>
    </div>
</form>

<style>
    @layer dlabsos.components {
        .rg-frame {
            margin: 0;
            width: 22rem; display: flex; flex-direction: column; gap: var(--dlabsos-space-2); padding: var(--dlabsos-space-4);
            background: var(--dlabsos-panel-bg); border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-lg); box-shadow: var(--dlabsos-shadow-lg);
        }
        .rg-head { display: flex; align-items: center; justify-content: space-between; }
        .rg-title { font-weight: 700; font-size: 1rem; }
        .rg-icon-btn {
            border: none; background: transparent; color: var(--dlabsos-text-muted); cursor: pointer;
            display: grid; place-items: center; padding: 0.25rem; border-radius: var(--dlabsos-radius-full);
        }
        .rg-icon-btn:hover { background: var(--dlabsos-surface-soft); color: var(--dlabsos-text); }
        .rg-actions { display: flex; justify-content: flex-end; }
    }
</style>
