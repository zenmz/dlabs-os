<!-- Member-side Organization Mode in DMarket: enroll via invite token & request activation from Org. -->
<script>
    import { onMount } from 'svelte';
    import {
        Alert,
        Badge,
        Button,
        Card,
        EmptyState,
        Input,
        PageHeader,
        SectionTitle,
        Select,
        Stack,
        Table,
        Textarea,
    } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';

    const { ctx } = useDmarket();
    const t = scopedT('dmarket');
    const base = `${ctx.apiBase || '/api/plugins/dmarket'}/org`;

    let loading = $state(false);
    let membership = $state(null);
    let requests = $state([]);

    // Join form
    let orgEndpointId = $state('');
    let displayName = $state('');
    let department = $state('');
    let inviteToken = $state('');

    // Request form
    let productId = $state('dlabsos-core');
    let requestType = $state('issue');
    let termDays = $state(365);
    let justification = $state('');

    const REQUEST_COLUMNS = $derived([
        { key: 'request_id', label: $t('org.colRequestId') },
        { key: 'product_id', label: $t('org.colProduct') },
        { key: 'request_type', label: $t('org.colType') },
        { key: 'term_days', label: $t('org.colTerm') },
        { key: 'status', label: $t('org.colStatus') },
        { key: 'review_note', label: $t('org.colNote') },
    ]);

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
        loading = true;
        try {
            const data = await api('/status');
            membership = data.membership;
            requests = data.requests || [];
        } finally {
            loading = false;
        }
    }

    async function joinOrg() {
        await api('/join', {
            method: 'POST',
            body: JSON.stringify({
                org_endpoint_id: orgEndpointId.trim(),
                display_name: displayName.trim(),
                department: department.trim() || null,
                invite_token: inviteToken.trim() || null,
            }),
        });
        await load();
        ctx?.ui?.toast?.({ message: $t('org.joinSent'), variant: 'success' });
    }

    async function leaveOrg() {
        await api('/leave', { method: 'POST' });
        await load();
        ctx?.ui?.toast?.({ message: $t('org.left'), variant: 'info' });
    }

    async function submitRequest() {
        await api('/requests', {
            method: 'POST',
            body: JSON.stringify({
                product_id: productId.trim(),
                request_type: requestType,
                term_days: Number(termDays),
                justification: justification.trim() || null,
            }),
        });
        justification = '';
        await load();
        ctx?.ui?.toast?.({ message: $t('org.requestSent'), variant: 'success' });
    }

    onMount(load);
</script>

<PageHeader title={$t('org.title')} nav={false} level={1}>
    <svelte:fragment slot="actions">
        {#if membership}
            <Button variant="secondary" icon="rotate-cw" on:click={load} loading={loading}>{$t('org.refresh')}</Button>
        {/if}
    </svelte:fragment>
</PageHeader>

<Stack direction="column" gap={4}>
    {#if !membership}
        <Card title={$t('org.enrollTitle')}>
            <Stack direction="column" gap={2}>
                <Input bind:value={orgEndpointId} placeholder={$t('org.endpointPlaceholder')} />
                <Input bind:value={displayName} placeholder={$t('org.displayNamePlaceholder')} />
                <Input bind:value={department} placeholder={$t('org.departmentPlaceholder')} />
                <Input bind:value={inviteToken} placeholder={$t('org.inviteTokenPlaceholder')} />
                <Button variant="primary" on:click={joinOrg} disabled={!orgEndpointId.trim() || !displayName.trim()}>
                    {$t('org.join')}
                </Button>
            </Stack>
        </Card>
    {:else if membership.status === 'pending'}
        <Alert variant="warn" title={$t('org.pendingTitle')}>
            {$t('org.pendingDesc', { id: membership.org_endpoint_id })}
        </Alert>
        <div>
            <Button variant="secondary" on:click={leaveOrg}>{$t('org.cancelRequest')}</Button>
        </div>
    {:else}
        <Card>
            <Stack direction="row" justify="between" align="center" wrap>
                <div>
                    <strong>{membership.org_name || membership.org_endpoint_id}</strong> ·
                    <Badge variant="success" text={$t('org.activeMember')} />
                    <div style="font-size: 0.82rem; opacity: 0.72;">
                        {$t('org.memberMeta', { department: membership.department || $t('org.departmentGeneral'), orgId: membership.org_id || '-' })}
                    </div>
                </div>
                <Button variant="danger" size="sm" on:click={leaveOrg}>{$t('org.leave')}</Button>
            </Stack>
        </Card>

        <Card title={$t('org.requestTitle')}>
            <Stack direction="column" gap={2}>
                <Input bind:value={productId} placeholder={$t('org.productIdPlaceholder')} />
                <Stack direction="row" gap={2}>
                    <Select bind:value={requestType} options={[
                        { value: 'issue', label: $t('org.typeIssue') },
                        { value: 'renew', label: $t('org.typeRenew') },
                        { value: 'migrate', label: $t('org.typeMigrate') },
                    ]} />
                    <Input type="number" bind:value={termDays} placeholder={$t('org.termPlaceholder')} />
                </Stack>
                <Textarea bind:value={justification} placeholder={$t('org.justificationPlaceholder')} />
                <Button variant="primary" on:click={submitRequest} disabled={!productId.trim()}>
                    {$t('org.submitRequest', { name: membership.org_name || $t('org.organizationFallback') })}
                </Button>
            </Stack>
        </Card>

        <SectionTitle text={$t('org.myRequests')} />
        {#if requests.length === 0}
            <EmptyState title={$t('org.emptyTitle')} description={$t('org.emptyDesc')} />
        {:else}
            <Card flush>
                <Table
                    columns={REQUEST_COLUMNS}
                    rows={requests.map((r) => ({ ...r, review_note: r.review_note || '-' }))}
                    rowKey="request_id"
                />
            </Card>
        {/if}
    {/if}
</Stack>
