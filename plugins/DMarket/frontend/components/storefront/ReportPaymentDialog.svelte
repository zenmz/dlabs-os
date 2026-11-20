<!-- Dialog body where the buyer reports a manual transfer (POST .../report-payment -> OrderService::reportPayment). -->
<script>
    import { Button, Input, Field } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';

    export let order;
    export let store;
    export let close;

    const t = scopedT('dmarket');

    let transferReference = '';
    let amountClaimed = order?.accepted_json?.amount_minor ?? '';
    let passphrase = '';
    let submitting = false;

    async function submit() {
        if (!transferReference.trim() || !amountClaimed || !passphrase.trim() || submitting) return;
        submitting = true;
        const updated = await store.reportPayment(order.order_id, {
            transferReference,
            amountClaimed: Number(amountClaimed),
            passphrase,
        });
        submitting = false;
        if (updated) close(true);
    }
</script>

<div class="dm-pay">
    <p class="dm-pay-title">{$t('pay.title', { orderId: order.order_id })}</p>

    <Field label={$t('pay.refLabel')} hint={$t('pay.refHint')} forId="dm-pay-ref">
        <Input id="dm-pay-ref" bind:value={transferReference} placeholder="TRX-2026-0001" />
    </Field>

    <Field label={$t('pay.amountLabel')} forId="dm-pay-amount">
        <Input id="dm-pay-amount" type="number" bind:value={amountClaimed} />
    </Field>

    <Field label={$t('pay.passphraseLabel')} hint={$t('pay.passphraseHint')} forId="dm-pay-passphrase">
        <Input id="dm-pay-passphrase" type="password" bind:value={passphrase} placeholder="••••••••••••••" />
    </Field>

    <div class="dm-pay-actions">
        <Button type="button" on:click={() => close(false)}>{$t('pay.cancel')}</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!transferReference.trim() || !amountClaimed || !passphrase.trim()} on:click={submit}>
            {$t('pay.submit')}
        </Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-pay { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 24rem; }
        .dm-pay-title { margin: 0; font-weight: 700; font-size: var(--dlabsos-fs-md); color: var(--dlabsos-text); }
        .dm-pay-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
