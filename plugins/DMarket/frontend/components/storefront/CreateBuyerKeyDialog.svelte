<!-- First order on this node: create the buyer key (POST /buyer-key), then sign the order with the same passphrase. -->
<script>
    import { Button, Input, Field } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';

    export let store;
    export let onCreated; // async (passphrase) => void
    export let close;

    const t = scopedT('dmarket');

    let passphrase = '';
    let confirmation = '';
    let submitting = false;

    $: meetsPolicy = passphrase.length >= 14;
    $: matches = passphrase === confirmation;
    $: canSubmit = meetsPolicy && matches && !submitting;

    async function submit() {
        if (!canSubmit) return;
        submitting = true;
        const created = await store.createBuyerKey(passphrase);
        if (created) await onCreated(passphrase);
        submitting = false;
        if (created) close(true);
    }
</script>

<div class="dm-bk">
    <p class="dm-bk-body">{$t('buyerKey.body')}</p>

    <Field label={$t('buyerKey.passphrase')} hint={$t('pay.passphraseHint')} forId="dm-bk-pass">
        <Input id="dm-bk-pass" type="password" bind:value={passphrase} invalid={!!passphrase && !meetsPolicy} />
    </Field>

    <Field label={$t('buyerKey.confirm')} hint={confirmation && !matches ? $t('buyerKey.mismatch') : ''} forId="dm-bk-confirm">
        <Input id="dm-bk-confirm" type="password" bind:value={confirmation} invalid={!!confirmation && !matches} />
    </Field>

    <div class="dm-bk-actions">
        <Button type="button" on:click={() => close(false)}>{$t('pay.cancel')}</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!canSubmit} on:click={submit}>{$t('buyerKey.submit')}</Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-bk { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dm-bk-body { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-bk-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); }
    }
</style>
