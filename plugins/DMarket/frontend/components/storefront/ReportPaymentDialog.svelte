<!-- Dialog body where the buyer reports a manual payment (POST .../report-payment -> OrderService::reportPayment): channel from the signed offer, reference, optional proof image. -->
<script>
    import { Button, Input, Field, FileDropzone } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import PaymentChannelList from './PaymentChannelList.svelte';

    export let order;
    export let store;
    export let close;

    const t = scopedT('dmarket');

    // the version the order points at, which the catalog drops once the seller publishes a newer one
    const offer = order?.offer ?? store.offerByHash(order?.request_json?.offer_hash);
    const channels = offer?.payment_channels ?? [];

    let selected = channels.length === 1 ? channels[0] : null;
    let transferReference = '';
    let amountClaimed = order?.accepted_json?.amount_minor ?? '';
    let passphrase = '';
    let proofBlobId = null;
    let uploading = false;
    let submitting = false;

    $: needsChannel = channels.length > 0 && !selected;
    $: isEwallet = selected && selected.kind !== 'bank_transfer';
    $: canSubmit = !!transferReference.trim() && !!amountClaimed && !!passphrase.trim() && !needsChannel && !uploading;

    async function onProof(files) {
        uploading = true;
        proofBlobId = await store.uploadPaymentProof(order.order_id, files[0]);
        uploading = false;
    }

    async function submit() {
        if (!canSubmit || submitting) return;
        submitting = true;
        const updated = await store.reportPayment(order.order_id, {
            transferReference,
            amountClaimed: Number(amountClaimed),
            proofBlobId,
            paymentChannel: selected,
            passphrase,
        });
        submitting = false;
        if (updated) close(true);
    }
</script>

<div class="dm-pay">
    <p class="dm-pay-title">{$t('pay.title', { orderId: order.order_id })}</p>

    {#if order?.accepted_json?.payment_instructions}
        <p class="dm-pay-instructions">{order.accepted_json.payment_instructions}</p>
    {/if}

    {#if channels.length > 0}
        <Field label={$t('pay.channelLabel')} hint={$t('pay.channelHint')}>
            <PaymentChannelList {channels} apiBase={store.apiBase} peer={offer?.seller_endpoint_id ?? null} selectable bind:selected />
        </Field>
    {/if}

    <Field label={$t('pay.refLabel')} hint={isEwallet ? $t('pay.refHintEwallet') : $t('pay.refHint')} forId="dm-pay-ref">
        <Input id="dm-pay-ref" bind:value={transferReference} placeholder="TRX-2026-0001" />
    </Field>

    <Field label={$t('pay.amountLabel')} forId="dm-pay-amount">
        <Input id="dm-pay-amount" type="number" bind:value={amountClaimed} />
    </Field>

    <Field label={$t('pay.proofLabel')}>
        <FileDropzone
            accept="image/png,image/jpeg,image/webp"
            label={uploading ? $t('pay.proofUploading') : proofBlobId ? $t('pay.proofReady') : $t('pay.proofDrop')}
            on:files={(e) => onProof(e.detail)}
        />
    </Field>

    <Field label={$t('pay.passphraseLabel')} hint={$t('pay.passphraseHint')} forId="dm-pay-passphrase">
        <Input id="dm-pay-passphrase" type="password" bind:value={passphrase} placeholder="••••••••••••••" />
    </Field>

    <div class="dm-pay-actions">
        <Button type="button" on:click={() => close(false)}>{$t('pay.cancel')}</Button>
        <Button type="submit" variant="primary" loading={submitting} disabled={!canSubmit} on:click={submit}>
            {$t('pay.submit')}
        </Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dm-pay { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 30rem; }
        .dm-pay-title { margin: 0; font-weight: 700; font-size: var(--dlabsos-fs-md); color: var(--dlabsos-text); }
        .dm-pay-instructions { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); white-space: pre-line; }
        .dm-pay-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-2); }
    }
</style>
