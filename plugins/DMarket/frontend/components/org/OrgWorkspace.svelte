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
    import { useDmarket } from '../../context.js';

    const { ctx } = useDmarket();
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

    const REQUEST_COLUMNS = [
        { key: 'request_id', label: 'Request ID' },
        { key: 'product_id', label: 'Product' },
        { key: 'request_type', label: 'Type' },
        { key: 'term_days', label: 'Term (d)' },
        { key: 'status', label: 'Status' },
        { key: 'review_note', label: 'Note' },
    ];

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
        ctx?.ui?.toast?.({ message: 'Join request sent to organization', variant: 'success' });
    }

    async function leaveOrg() {
        await api('/leave', { method: 'POST' });
        await load();
        ctx?.ui?.toast?.({ message: 'Left organization', variant: 'info' });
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
        ctx?.ui?.toast?.({ message: 'Activation request sent to organization', variant: 'success' });
    }

    onMount(load);
</script>

<PageHeader title="Organization Mode" nav={false} level={1}>
    <svelte:fragment slot="actions">
        {#if membership}
            <Button variant="secondary" icon="rotate-cw" on:click={load} loading={loading}>Refresh</Button>
        {/if}
    </svelte:fragment>
</PageHeader>

<Stack direction="column" gap={4}>
    {#if !membership}
        <Card title="Enroll in an Organization">
            <Stack direction="column" gap={2}>
                <Input bind:value={orgEndpointId} placeholder="Organization P2P Endpoint ID" />
                <Input bind:value={displayName} placeholder="Your Display Name" />
                <Input bind:value={department} placeholder="Department (optional)" />
                <Input bind:value={inviteToken} placeholder="Invite Token (ORG-..., optional for auto-approval)" />
                <Button variant="primary" on:click={joinOrg} disabled={!orgEndpointId.trim() || !displayName.trim()}>
                    Join Organization
                </Button>
            </Stack>
        </Card>
    {:else if membership.status === 'pending'}
        <Alert variant="warn" title="Enrollment Pending">
            Waiting for Organization Admin ({membership.org_endpoint_id}) to approve your membership.
        </Alert>
        <div>
            <Button variant="secondary" on:click={leaveOrg}>Cancel Request</Button>
        </div>
    {:else}
        <Card>
            <Stack direction="row" justify="between" align="center" wrap>
                <div>
                    <strong>{membership.org_name || membership.org_endpoint_id}</strong> ·
                    <Badge variant="success" text="Active Member" />
                    <div style="font-size: 0.82rem; opacity: 0.72;">
                        Department: {membership.department || 'General'} · Org ID: {membership.org_id || '-'}
                    </div>
                </div>
                <Button variant="danger" size="sm" on:click={leaveOrg}>Leave Organization</Button>
            </Stack>
        </Card>

        <Card title="Request Software / License Activation">
            <Stack direction="column" gap={2}>
                <Input bind:value={productId} placeholder="Product ID (e.g. dlabsos-core, dlabsos-dkit)" />
                <Stack direction="row" gap={2}>
                    <Select bind:value={requestType} options={[
                        { value: 'issue', label: 'New Activation' },
                        { value: 'renew', label: 'Renewal' },
                        { value: 'migrate', label: 'Device Migration' },
                    ]} />
                    <Input type="number" bind:value={termDays} placeholder="Term (days)" />
                </Stack>
                <Textarea bind:value={justification} placeholder="Business justification / project note" />
                <Button variant="primary" on:click={submitRequest} disabled={!productId.trim()}>
                    Submit Request to {membership.org_name || 'Organization'}
                </Button>
            </Stack>
        </Card>

        <SectionTitle text="My Organization Requests" />
        {#if requests.length === 0}
            <EmptyState title="No Requests Yet" description="Submit a request above and track Org & DLabs activation status here." />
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
