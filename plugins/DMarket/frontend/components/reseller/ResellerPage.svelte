<!-- Reseller & Influencer Console inside DMarket: My Partnerships + Store Reseller Management. -->
<script>
    import { onMount } from 'svelte';
    import {
        Badge,
        Button,
        Card,
        Checkbox,
        EmptyState,
        Field,
        Grid,
        Input,
        Muted,
        PageHeader,
        SectionTitle,
        Select,
        Stack,
        StatTile,
        Table,
        Tabs,
    } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';

    const { ctx } = useDmarket();
    const t = scopedT('dmarket');
    const base = `${ctx.apiBase || '/api/plugins/dmarket'}/reseller`;

    let tab = $state('reseller');
    let myAgreements = $state([]);
    let storeAgreements = $state([]);
    let sales = $state([]);
    let storePolicy = $state(null);

    // Direct issue / promo grant form
    let selectedAgreementId = $state('');
    let buyerPubkey = $state('');
    let productId = $state('dlabsos-core');
    let grossAmount = $state(0);

    // Store policy form
    let openForReseller = $state(true);
    let autoApprove = $state(false);
    let defaultMode = $state('consignment');
    let defaultCommType = $state('percent');
    let defaultCommVal = $state(20);
    let defaultQuota = $state('');

    // Dynamic quota edit & inline counter-offer editor
    let quotaInputs = $state({});
    let counterDrafts = $state({});

    const SALES_COLUMNS = $derived([
        { key: 'sale_id', label: $t('reseller.colSaleId') },
        { key: 'product_id', label: $t('reseller.colProduct') },
        { key: 'buyer_node_pubkey', label: $t('reseller.colBuyer') },
        { key: 'gross_amount_minor', label: $t('reseller.colGross') },
        { key: 'reseller_share_minor', label: $t('reseller.colShare') },
        { key: 'settlement_status', label: $t('reseller.colStatus') },
    ]);

    const myAgreementIds = $derived(new Set(myAgreements.map((a) => a.agreement_id)));
    const storeAgreementIds = $derived(new Set(storeAgreements.map((a) => a.agreement_id)));
    const mySales = $derived(sales.filter((s) => myAgreementIds.has(s.agreement_id)));
    const storeSales = $derived(sales.filter((s) => storeAgreementIds.has(s.agreement_id)));

    async function api(path, options = {}) {
        const res = await fetch(`${base}${path}`, {
            headers: {
                'Content-Type': 'application/json',
                'X-Requested-With': 'XMLHttpRequest',
                ...(options.headers || {}),
            },
            ...options,
        });
        const data = await res.json().catch(() => ({}));
        if (!res.ok) {
            const msg = data.message || data.error || `HTTP ${res.status}`;
            ctx?.ui?.toast?.({ message: msg, variant: 'danger' });
            throw new Error(msg);
        }
        return data;
    }

    async function load() {
        const data = await api('/overview');
        myAgreements = data.my_agreements || [];
        storeAgreements = data.store_agreements || [];
        sales = data.sales || [];
        storePolicy = data.store_policy;
        if (storePolicy) {
            openForReseller = Boolean(storePolicy.open_for_reseller);
            autoApprove = Boolean(storePolicy.auto_approve);
            defaultMode = storePolicy.default_settlement_mode || 'consignment';
            defaultCommType = storePolicy.default_commission_type || 'percent';
            defaultCommVal = storePolicy.default_commission_value ?? 20;
            defaultQuota = storePolicy.default_quota_limit ?? '';
        }
        if (!selectedAgreementId) {
            const firstActive = myAgreements.find((a) => a.status === 'active');
            if (firstActive) selectedAgreementId = firstActive.agreement_id;
        }
    }

    async function acceptCounter(agreementId) {
        await api(`/agreements/${encodeURIComponent(agreementId)}/accept-counter`, { method: 'POST' });
        await load();
        ctx?.ui?.toast?.({ message: $t('reseller.counterAccepted'), variant: 'success' });
    }

    async function issueSaleOrGrant() {
        await api(`/agreements/${encodeURIComponent(selectedAgreementId)}/issue`, {
            method: 'POST',
            body: JSON.stringify({
                buyer_node_pubkey: buyerPubkey.trim(),
                product_id: productId.trim(),
                gross_amount_minor: Number(grossAmount),
            }),
        });
        buyerPubkey = '';
        await load();
        ctx?.ui?.toast?.({ message: $t('reseller.saleRecorded'), variant: 'success' });
    }

    async function savePolicy() {
        await api('/store/policy', {
            method: 'POST',
            body: JSON.stringify({
                open_for_reseller: openForReseller,
                auto_approve: autoApprove,
                default_settlement_mode: defaultMode,
                default_commission_type: defaultCommType,
                default_commission_value: Number(defaultCommVal),
                default_quota_limit: defaultQuota !== '' ? Number(defaultQuota) : null,
            }),
        });
        await load();
        ctx?.ui?.toast?.({ message: $t('reseller.policySaved'), variant: 'success' });
    }

    function openCounterEditor(agr) {
        counterDrafts = {
            ...counterDrafts,
            [agr.agreement_id]: {
                settlement_mode: agr.settlement_mode || 'consignment',
                commission_type: agr.commission_type || 'percent',
                commission_value: agr.commission_value ?? 20,
                dynamic_quota: agr.dynamic_quota ?? '',
                terms_note: agr.terms_note ?? '',
            },
        };
    }

    function closeCounterEditor(agreementId) {
        const next = { ...counterDrafts };
        delete next[agreementId];
        counterDrafts = next;
    }

    async function submitCounter(agreementId) {
        const draft = counterDrafts[agreementId];
        if (!draft) return;
        await reviewApp(agreementId, 'counter', {
            settlement_mode: draft.settlement_mode,
            commission_type: draft.commission_type,
            commission_value: Number(draft.commission_value),
            dynamic_quota: draft.dynamic_quota !== '' && draft.dynamic_quota !== null ? Number(draft.dynamic_quota) : null,
            terms_note: draft.terms_note || null,
        });
        closeCounterEditor(agreementId);
    }

    async function reviewApp(agreementId, decision, extra = {}) {
        await api(`/store/agreements/${encodeURIComponent(agreementId)}/review`, {
            method: 'POST',
            body: JSON.stringify({ decision, ...extra }),
        });
        await load();
        ctx?.ui?.toast?.({ message: `Application ${decision}ed`, variant: 'success' });
    }

    async function updateQuota(agreementId) {
        const raw = quotaInputs[agreementId];
        await api(`/store/agreements/${encodeURIComponent(agreementId)}/quota`, {
            method: 'POST',
            body: JSON.stringify({
                dynamic_quota: raw !== undefined && raw !== '' ? Number(raw) : null,
            }),
        });
        await load();
        ctx?.ui?.toast?.({ message: $t('reseller.quotaUpdated'), variant: 'success' });
    }

    async function settleSale(saleId) {
        await api(`/store/sales/${encodeURIComponent(saleId)}/settle`, { method: 'POST' });
        await load();
        ctx?.ui?.toast?.({ message: $t('reseller.commissionSettled'), variant: 'success' });
    }

    function statusVariant(s) {
        if (['active', 'settled'].includes(s)) return 'success';
        if (['pending_store', 'counter_offered', 'pending'].includes(s)) return 'warn';
        if (['rejected', 'suspended'].includes(s)) return 'danger';
        return 'neutral';
    }

    onMount(load);
</script>

<PageHeader title={$t('reseller.title')} nav={false} level={1}>
    <svelte:fragment slot="actions">
        <Button variant="secondary" icon="rotate-cw" on:click={load}>{$t('reseller.refresh')}</Button>
    </svelte:fragment>
</PageHeader>

<Stack direction="column" gap={4}>
    <Tabs bind:active={tab} variant="pills" tabs={[
        { value: 'reseller', label: $t('reseller.tabMy') },
        { value: 'store', label: $t('reseller.tabStore') },
    ]} />

    {#if tab === 'reseller'}
        <Grid cols={3} gap={3}>
            <StatTile label={$t('reseller.statActive')} value={String(myAgreements.filter((a) => a.status === 'active').length)} />
            <StatTile label={$t('reseller.statCounter')} value={String(myAgreements.filter((a) => a.status === 'counter_offered').length)} />
            <StatTile label={$t('reseller.statSales')} value={String(mySales.length)} />
        </Grid>

        <SectionTitle text={$t('reseller.myAgreements')} />
        {#if myAgreements.length === 0}
            <EmptyState icon="badge-percent" title={$t('reseller.noPartnershipsTitle')} description={$t('reseller.noPartnershipsDesc')} />
        {:else}
            <Stack direction="column" gap={2}>
                {#each myAgreements as agr (agr.agreement_id)}
                    <Card>
                        <Stack direction="row" justify="between" align="center" wrap>
                            <div>
                                <strong>{agr.target_name}</strong> ({agr.role} · {agr.settlement_mode}) ·
                                <Badge variant={statusVariant(agr.status)} text={agr.status} />
                                <div class="dm-res-meta">
                                    Commission: {agr.commission_value}{agr.commission_type === 'percent' ? '%' : ' minor'} ·
                                    Quota: {agr.used_quota} / {agr.dynamic_quota === null ? 'Dynamic (Unlimited)' : agr.dynamic_quota}
                                </div>
                                {#if agr.terms_note}
                                    <Muted text={agr.terms_note} />
                                {/if}
                            </div>
                            {#if agr.status === 'counter_offered'}
                                <Button size="sm" variant="primary" on:click={() => acceptCounter(agr.agreement_id)}>
                                    {$t('reseller.acceptCounter')}
                                </Button>
                            {/if}
                        </Stack>
                    </Card>
                {/each}
            </Stack>
        {/if}

        <Card title={$t('reseller.directIssue')}>
            <Stack direction="column" gap={2}>
                <Select
                    bind:value={selectedAgreementId}
                    placeholder={$t('reseller.selectAgreement')}
                    options={myAgreements.filter((a) => a.status === 'active').map((a) => ({
                        value: a.agreement_id,
                        label: `${a.target_name} (${a.role} · ${a.settlement_mode})`,
                    }))}
                />
                <Input bind:value={buyerPubkey} placeholder={$t('reseller.buyerPubkeyPlaceholder')} />
                <Stack direction="row" gap={2}>
                    <Input bind:value={productId} placeholder={$t('reseller.productIdPlaceholder')} />
                    <Input type="number" bind:value={grossAmount} placeholder={$t('reseller.grossPlaceholder')} />
                </Stack>
                <Button variant="primary" disabled={!selectedAgreementId || !buyerPubkey.trim()} on:click={issueSaleOrGrant}>
                    {$t('reseller.issueBtn')}
                </Button>
            </Stack>
        </Card>

        {#if mySales.length > 0}
            <SectionTitle text={$t('reseller.ledgerTitle')} />
            <Card flush>
                <Table columns={SALES_COLUMNS} rows={mySales} rowKey="sale_id" />
            </Card>
        {/if}
    {:else}
        <Card title={$t('reseller.storePolicy')}>
            <Stack direction="column" gap={3}>
                <Stack direction="row" gap={3} wrap>
                    <Checkbox bind:checked={openForReseller} label={$t('reseller.openForReseller')} />
                    <Checkbox bind:checked={autoApprove} label={$t('reseller.autoApprove')} />
                </Stack>
                <Grid min="12rem" gap={2}>
                    <Field label={$t('reseller.settlementMode')} forId="dm-pol-mode">
                        <Select id="dm-pol-mode" bind:value={defaultMode} options={[
                            { value: 'consignment', label: $t('reseller.modeConsignment') },
                            { value: 'free_grant', label: $t('reseller.modeFreeGrant') },
                            { value: 'prepaid', label: $t('reseller.modePrepaid') },
                        ]} />
                    </Field>
                    <Field label={$t('reseller.commissionType')} forId="dm-pol-ctype">
                        <Select id="dm-pol-ctype" bind:value={defaultCommType} options={[
                            { value: 'percent', label: $t('reseller.commPercent') },
                            { value: 'fixed', label: $t('reseller.commFixed') },
                        ]} />
                    </Field>
                    <Field label={$t('reseller.commissionValue')} forId="dm-pol-cval">
                        <Input id="dm-pol-cval" type="number" bind:value={defaultCommVal} placeholder="20" />
                    </Field>
                    <Field label={$t('reseller.requestedQuota')} forId="dm-pol-quota">
                        <Input id="dm-pol-quota" type="number" bind:value={defaultQuota} placeholder={$t('reseller.quotaDynamic')} />
                    </Field>
                </Grid>
                <div>
                    <Button variant="primary" on:click={savePolicy}>{$t('reseller.savePolicy')}</Button>
                </div>
            </Stack>
        </Card>

        <SectionTitle text={$t('reseller.storeApps')} />
        {#if storeAgreements.length === 0}
            <EmptyState icon="store" title={$t('reseller.noAppsTitle')} description={$t('reseller.noAppsDesc')} />
        {:else}
            <Stack direction="column" gap={2}>
                {#each storeAgreements as agr (agr.agreement_id)}
                    <Card>
                        <Stack direction="column" gap={2}>
                            <Stack direction="row" justify="between" align="center" wrap>
                                <div>
                                    <strong>{agr.reseller_name}</strong> ({agr.role} · {agr.settlement_mode}) ·
                                    <Badge variant={statusVariant(agr.status)} text={agr.status} />
                                    <div class="dm-res-meta">
                                        Terms: {agr.commission_value}{agr.commission_type === 'percent' ? '%' : ' minor'} ·
                                        Used: {agr.used_quota} / {agr.dynamic_quota === null ? 'Unlimited' : agr.dynamic_quota}
                                    </div>
                                    {#if agr.terms_note}
                                        <Muted text={agr.terms_note} />
                                    {/if}
                                </div>
                                <Stack direction="row" gap={2} align="center" wrap>
                                    {#if agr.status === 'pending_store'}
                                        <Button size="sm" variant="primary" on:click={() => reviewApp(agr.agreement_id, 'approve')}>
                                            {$t('reseller.approve')}
                                        </Button>
                                        <Button size="sm" variant="secondary" on:click={() => openCounterEditor(agr)}>
                                            {$t('reseller.counter')}
                                        </Button>
                                        <Button size="sm" variant="danger" on:click={() => reviewApp(agr.agreement_id, 'reject')}>
                                            {$t('reseller.reject')}
                                        </Button>
                                    {:else if agr.status === 'active'}
                                        <Input size="sm" type="number" bind:value={quotaInputs[agr.agreement_id]} placeholder={$t('reseller.newQuotaPlaceholder')} />
                                        <Button size="sm" variant="secondary" on:click={() => updateQuota(agr.agreement_id)}>
                                            {$t('reseller.setQuota')}
                                        </Button>
                                    {/if}
                                </Stack>
                            </Stack>

                            {#if counterDrafts[agr.agreement_id]}
                                <div class="dm-counter-box">
                                    <Grid min="10rem" gap={2}>
                                        <Select bind:value={counterDrafts[agr.agreement_id].settlement_mode} options={[
                                            { value: 'consignment', label: $t('reseller.modeConsignmentShort') },
                                            { value: 'free_grant', label: $t('reseller.modeFreeGrantShort') },
                                            { value: 'prepaid', label: $t('reseller.modePrepaidShort') },
                                        ]} />
                                        <Select bind:value={counterDrafts[agr.agreement_id].commission_type} options={[
                                            { value: 'percent', label: $t('reseller.commPercent') },
                                            { value: 'fixed', label: $t('reseller.commFixed') },
                                        ]} />
                                        <Input type="number" bind:value={counterDrafts[agr.agreement_id].commission_value} placeholder={$t('reseller.commissionPlaceholder')} />
                                        <Input type="number" bind:value={counterDrafts[agr.agreement_id].dynamic_quota} placeholder={$t('reseller.quotaPlaceholder')} />
                                    </Grid>
                                    <Input bind:value={counterDrafts[agr.agreement_id].terms_note} placeholder={$t('reseller.counterNotePlaceholder')} />
                                    <Stack direction="row" gap={2} justify="end">
                                        <Button size="sm" variant="secondary" on:click={() => closeCounterEditor(agr.agreement_id)}>
                                            {$t('reseller.cancel')}
                                        </Button>
                                        <Button size="sm" variant="primary" on:click={() => submitCounter(agr.agreement_id)}>
                                            {$t('reseller.sendCounter')}
                                        </Button>
                                    </Stack>
                                </div>
                            {/if}
                        </Stack>
                    </Card>
                {/each}
            </Stack>
        {/if}

        <SectionTitle text={$t('reseller.ledgerTitle')} />
        {#if storeSales.length > 0}
            <Card flush>
                <Table columns={SALES_COLUMNS} rows={storeSales} rowKey="sale_id" />
            </Card>
            <Stack direction="row" gap={2} wrap>
                {#each storeSales.filter((s) => s.settlement_status === 'pending') as sale (sale.sale_id)}
                    <Button size="sm" variant="primary" on:click={() => settleSale(sale.sale_id)}>
                        {$t('reseller.settle')} {sale.sale_id}
                    </Button>
                {/each}
            </Stack>
        {:else}
            <EmptyState compact>{$t('reseller.statSales')}: 0</EmptyState>
        {/if}
    {/if}
</Stack>

<style>
    @layer dlabsos.components {
        .dm-res-meta {
            font-size: var(--dlabsos-fs-sm);
            color: var(--dlabsos-text-muted);
        }
        .dm-counter-box {
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-2);
            padding-top: var(--dlabsos-space-2);
            border-top: 1px solid var(--dlabsos-panel-border);
        }
    }
</style>
