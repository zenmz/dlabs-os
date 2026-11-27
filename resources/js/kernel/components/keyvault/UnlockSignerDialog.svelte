<!--
  UnlockSignerDialog: shared kernel dialog body (ctx.ui.dialog, chrome:true), superset of the dmarket-* plugin copies.
  Props-only because the store shape differs across plugins: admin variants use store.signer[kind] = { unlocked, unlocking, certId } with store.unlockSigner(kind, passphrase); the reseller variant uses a flat store.signer with store.unlockSigner(passphrase).
  The host resolves the store and passes a normalized `signer` + passphrase-only `onUnlock`; this also fits the dialog being mounted in a portal outside the context tree.
-->
<script>
    import { Button, Input, Checkbox, Field } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';

    export let signer; // { unlocked, unlocking, certId? } — certId optional (the reseller variant has none)
    export let kind = 'operational'; // 'operational' | 'release' — only used when signer.certId exists
    export let title = ''; // label override; empty = derived from certId/kind
    export let description = ''; // replacement for the cert meta text (reseller variant)
    export let checkboxLabel = '';
    export let onUnlock; // async (passphrase) => void | false; false keeps the dialog open
    export let close;

    let passphrase = '';
    let remember = true;

    $: resolvedTitle = title || (signer?.certId ? (kind === 'release' ? $t('unlockSigner.releaseSigner') : $t('unlockSigner.operationalSigner')) : $t('unlockSigner.signer'));

    async function submit() {
        if (!passphrase.trim() || signer.unlocking) return;
        // a host that verifies the passphrase returns false on a typo, so the dialog stays open for a retry
        if ((await onUnlock(passphrase)) === false) {
            passphrase = '';
            return;
        }
        close(true);
    }
</script>

<div class="dl-unlock">
    <p class="dl-unlock-title">⚿ {$t('unlockSigner.unlock')} {resolvedTitle}</p>

    {#if signer?.certId}
        <dl class="dl-unlock-meta">
            <div><dt>{$t('unlockSigner.cert')}</dt><dd>{signer.certId} ({kind})</dd></div>
            <div><dt>{$t('unlockSigner.machine')}</dt><dd>{$t('unlockSigner.machineBound')}</dd></div>
        </dl>
    {:else if description}
        <p class="dl-unlock-desc">{description}</p>
    {/if}

    <Field label={$t('unlockSigner.passphrase')} hint={$t('unlockSigner.passphraseHint')}>
        <Input type="password" bind:value={passphrase} placeholder="••••••••••••••" data-autofocus />
    </Field>

    <Checkbox bind:checked={remember} label={checkboxLabel || $t('unlockSigner.remember')} />

    <div class="dl-unlock-actions">
        <Button type="button" on:click={() => close(false)}>{$t('dialog.cancel')}</Button>
        <Button type="submit" variant="primary" loading={signer.unlocking} disabled={!passphrase.trim()} on:click={submit}>{$t('unlockSigner.unlock')}</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dl-unlock { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 22rem; }
        .dl-unlock-title { margin: 0; font-weight: 700; font-size: var(--dlabsos-fs-md); color: var(--dlabsos-text); }
        .dl-unlock-meta { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin: 0; font-size: var(--dlabsos-fs-sm); }
        .dl-unlock-meta div { display: flex; justify-content: space-between; gap: var(--dlabsos-space-3); }
        .dl-unlock-meta dt { color: var(--dlabsos-text-muted); margin: 0; }
        .dl-unlock-meta dd { margin: 0; color: var(--dlabsos-text); }
        .dl-unlock-desc { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dl-unlock-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
