<!-- Dialog opened from StoreDetail ("Become a Reseller") to propose Reseller/Influencer terms. -->
<script>
    import { Button, Field, Input, Select, Stack, Textarea } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';

    let { ctx, targetStore, close, onClose, onSubmitted } = $props();
    const t = scopedT('dmarket');

    let resellerName = $state('');
    let role = $state('reseller');
    let settlementMode = $state('consignment');
    let commissionType = $state('percent');
    let commissionValue = $state(20);
    let dynamicQuota = $state('');
    let termsNote = $state('');
    let busy = $state(false);

    function dismiss(result) {
        close?.(result);
        onClose?.(result);
    }

    async function submit() {
        if (!resellerName.trim() || busy) return;
        busy = true;
        try {
            const res = await fetch(`${ctx.apiBase || '/api/plugins/dmarket'}/reseller/apply`, {
                method: 'POST',
                headers: {
                    'Content-Type': 'application/json',
                    'X-Requested-With': 'XMLHttpRequest',
                },
                body: JSON.stringify({
                    target_store_pubkey: targetStore.cert_id || targetStore.store_pubkey || targetStore.store_id,
                    target_endpoint_id: targetStore.endpoint_id,
                    target_name: targetStore.display_name,
                    reseller_name: resellerName.trim(),
                    role,
                    settlement_mode: settlementMode,
                    commission_type: commissionType,
                    commission_value: Number(commissionValue),
                    dynamic_quota: dynamicQuota !== '' ? Number(dynamicQuota) : null,
                    terms_note: termsNote.trim() || null,
                }),
            });
            const data = await res.json().catch(() => ({}));
            if (!res.ok) {
                throw new Error(data.message || `HTTP ${res.status}`);
            }
            ctx?.ui?.toast?.({ message: $t('reseller.applicationSent'), variant: 'success' });
            onSubmitted?.(data.agreement);
            dismiss(data.agreement);
        } catch (e) {
            ctx?.ui?.toast?.({ message: e.message || $t('reseller.applyFailed'), variant: 'danger' });
        } finally {
            busy = false;
        }
    }
</script>

<Stack direction="column" gap={3}>
    <Field label={$t('reseller.yourName')} forId="dm-res-name" required>
        <Input id="dm-res-name" bind:value={resellerName} placeholder="DLabs Partner / Channel" />
    </Field>

    <Stack direction="row" gap={2}>
        <Field label={$t('reseller.role')} forId="dm-res-role">
            <Select id="dm-res-role" bind:value={role} options={[
                { value: 'reseller', label: $t('reseller.roleReseller') },
                { value: 'influencer', label: $t('reseller.roleInfluencer') },
            ]} />
        </Field>
        <Field label={$t('reseller.settlementMode')} forId="dm-res-mode">
            <Select id="dm-res-mode" bind:value={settlementMode} options={[
                { value: 'consignment', label: $t('reseller.modePayLater') },
                { value: 'free_grant', label: $t('reseller.modeFreePromo') },
                { value: 'prepaid', label: $t('reseller.modePrepaid') },
            ]} />
        </Field>
    </Stack>

    <Stack direction="row" gap={2}>
        <Field label={$t('reseller.commissionType')} forId="dm-res-ctype">
            <Select id="dm-res-ctype" bind:value={commissionType} options={[
                { value: 'percent', label: $t('reseller.commPercentage') },
                { value: 'fixed', label: $t('reseller.commFixed') },
            ]} />
        </Field>
        <Field label={$t('reseller.commissionValue')} forId="dm-res-cval">
            <Input id="dm-res-cval" type="number" bind:value={commissionValue} placeholder="20" />
        </Field>
    </Stack>

    <Field label={$t('reseller.requestedQuota')} forId="dm-res-quota">
        <Input id="dm-res-quota" type="number" bind:value={dynamicQuota} placeholder={$t('reseller.quotaUnlimited')} />
    </Field>

    <Field label={$t('reseller.termsNote')} forId="dm-res-note">
        <Textarea id="dm-res-note" rows={3} bind:value={termsNote} placeholder={$t('reseller.termsNotePlaceholder')} />
    </Field>

    <div class="dlabsos-modal-actions">
        <Button type="button" variant="secondary" on:click={() => dismiss()}>{$t('reseller.cancel')}</Button>
        <Button type="submit" variant="primary" loading={busy} disabled={busy || !resellerName.trim()} on:click={submit}>
            {$t('reseller.submitApp')}
        </Button>
    </div>
</Stack>
