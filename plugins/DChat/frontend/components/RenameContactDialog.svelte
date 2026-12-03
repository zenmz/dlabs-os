<script>
    // Local name override (local_name) for one contact. Only applies on our side; does not affect what the contact broadcasts. chrome:false, portal.
    import { Button, Icon, Input, Muted, Toggle } from '@dlabsos/ui';
    import { shortId } from '../lib/format.js';
    import { scopedT } from '@dlabsos/i18n';
    const t = scopedT('dchat');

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

<!-- chrome:false (bare): the form is built here so Enter in the rename field saves. -->
<form class="dlabsos-dialog-frame rc-frame" on:submit|preventDefault={() => save(value)}>
    <div class="rc-head">
        <span class="rc-title">{$t('ui.rename.title')}</span>
        <button class="rc-icon-btn" type="button" aria-label={$t('ui.rename.close')} on:click={() => close()}>
            <Icon name="x" size={16} />
        </button>
    </div>
    <Muted>{$t('ui.rename.localOnly', { name: conv.title })}</Muted>
    <!-- data-autofocus="select": same focus mechanism as core Modal (select-all like a native rename). -->
    <Input bind:value placeholder={conv.title || shortId(conv.cid)} data-autofocus="select" />
    <Toggle checked={autoConnect} label={$t('ui.rename.autoConnectLabel')} on:change={toggleAutoConnect} />
    <Muted>{$t('ui.rename.autoConnect')}</Muted>
    <div class="rc-actions">
        <!-- Only Save is the submit; "Remove override" stays click-only (type="button"). -->
        <Button type="button" size="sm" variant="ghost" disabled={saving} on:click={() => save(null)}>{$t('ui.rename.removeOverride')}</Button>
        <Button type="submit" size="sm" variant="primary" disabled={saving || !value.trim()}>
            {saving ? $t('ui.rename.saving') : $t('ui.rename.save')}
        </Button>
    </div>
</form>

<style>
    @layer dlabsos.components {
        .rc-frame {
            /* .rc-frame is a <form>: zero the UA default margin (same pattern as core Modal). */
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
