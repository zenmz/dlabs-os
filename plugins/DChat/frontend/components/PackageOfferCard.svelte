<script>
    import { onMount, onDestroy } from 'svelte';
    import { Badge, Button, Spinner } from '@dlabsos/ui';
    import Package from '@lucide/svelte/icons/package';

    import { createApi } from '../lib/packageApi.js';
    import { formatBytes, stateVariant } from '../lib/format.js';
    import { useDchat } from '../context.js';

    export let jobId;

    const { ctx } = useDchat();
    const api = createApi(ctx.apiBase);
    const t = ctx.t;

    let job = null;
    let error = '';
    let busy = false;
    let timer;

    // The card and the offer arrive via two separate mailbox frames, order not guaranteed;
    // a card ahead of its offer shows "waiting for details", not an error.
    async function refresh() {
        try {
            job = (await api.job(jobId)).job;
            error = '';
        } catch (e) {
            job = null;
            error = e.message;
        }
    }

    function bergerak(state) {
        return ['offered', 'accepted', 'sent', 'installing'].includes(state);
    }

    onMount(() => {
        refresh();
        timer = setInterval(() => {
            if (!job || bergerak(job.state)) refresh();
        }, 3000);
    });

    onDestroy(() => clearInterval(timer));

    // Only meaningful on the RECEIVER side and only WHILE awaiting a decision: `installed_version` is read from the machine
    // showing the card, so on the sender it is always set, and after install it names the package that just landed.
    $: menimpa = job?.direction === 'inbound'
        && job?.state === 'offered'
        && job?.installed_version != null;

    async function decide(accept) {
        if (busy) return;

        if (accept) {
            const pesan = menimpa
                ? $t('offer.replaceConfirm', {
                    name: job.name ?? job.slug,
                    installed: job.installed_version,
                    incoming: job.version ?? '?',
                })
                : $t('offer.installConfirm', { name: job.name ?? job.slug, version: job.version ?? '?' });

            // Replacing requires typing the slug: one click is too thin for an operation that replaces a package this machine already trusts.
            const ok = await ctx.ui.confirm({
                message: pesan,
                confirmWord: menimpa ? job.slug : null,
                confirmLabel: menimpa ? $t('offer.replace') : $t('offer.install'),
            });

            if (!ok) return;
        }

        busy = true;
        try {
            job = (accept ? await api.accept(jobId) : await api.decline(jobId)).job;
            error = '';
        } catch (e) {
            error = e.message;
        } finally {
            busy = false;
        }
    }

    async function selaluTerima() {
        const ok = await ctx.ui.confirm({
            message: $t('offer.autoConfirm'),
            confirmWord: 'otomatis',
            confirmLabel: $t('offer.autoEnable'),
        });
        if (!ok) return;

        try {
            await api.allowAutoSender({ endpoint_id: job.peer_endpoint_id });
            ctx.ui.toast($t('offer.autoEnabled'));
        } catch (e) {
            error = e.message;
        }
    }
</script>

<div class="dcp-card">
    <div class="dcp-head">
        <Package size={14} />
        <span class="dcp-kind">{$t('offer.kind')}</span>
        {#if job}
            <Badge variant={stateVariant(job.state)}>{$t(`state.${job.state}`)}</Badge>
        {/if}
    </div>

    {#if !job && !error}
        <div class="dcp-wait"><Spinner size={14} /> {$t('offer.waitingDetails')}</div>
    {:else if error}
        <div class="dcp-error">{error}</div>
    {:else}
        <div class="dcp-name">{job.name ?? job.slug}</div>
        <div class="dcp-meta">
            {job.type} · {job.version ?? '—'} · {formatBytes(job.size)}
        </div>

        {#if menimpa}
            <!-- Replacing an installed package differs from a fresh install; without the numbers they look identical. -->
            <div class="dcp-replace">
                {$t('offer.replaces', { installed: job.installed_version, incoming: job.version ?? '?' })}
            </div>
        {/if}

        {#if job.reason}
            <div class="dcp-reason">{job.reason}</div>
        {/if}

        {#if job.direction === 'inbound' && job.state === 'offered'}
            <div class="dcp-warn">{$t('offer.runsAsServer')}</div>
            <div class="dcp-actions">
                <Button size="sm" disabled={busy} on:click={() => decide(true)}>
                    {menimpa ? $t('offer.replace') : $t('offer.install')}
                </Button>
                <Button size="sm" variant="ghost" disabled={busy} on:click={() => decide(false)}>
                    {$t('offer.decline')}
                </Button>
                <button class="dcp-auto" type="button" on:click={selaluTerima}>{$t('offer.auto')}</button>
            </div>
        {/if}
    {/if}
</div>

<style>
    .dcp-card {
        display: flex;
        flex-direction: column;
        gap: 4px;
        padding: 10px 12px;
        border: 1px solid var(--dlabsos-border);
        border-radius: var(--dlabsos-radius-md, 10px);
        background: var(--dlabsos-surface-2, transparent);
        min-width: 240px;
    }
    .dcp-head {
        display: flex;
        align-items: center;
        gap: 6px;
        color: var(--dlabsos-text-muted);
        font-size: 11px;
    }
    .dcp-kind { text-transform: uppercase; letter-spacing: 0.04em; }
    .dcp-name { font-weight: 600; }
    .dcp-meta, .dcp-replace, .dcp-reason, .dcp-warn, .dcp-wait {
        font-size: 12px;
        color: var(--dlabsos-text-muted);
    }
    .dcp-wait { display: flex; align-items: center; gap: 6px; }
    .dcp-replace { color: var(--dlabsos-warning, #b45309); }
    .dcp-error, .dcp-warn { color: var(--dlabsos-danger, #b91c1c); }
    .dcp-actions { display: flex; align-items: center; gap: 6px; margin-top: 6px; }
    .dcp-auto {
        background: none;
        border: 0;
        padding: 0;
        font-size: 11px;
        color: var(--dlabsos-text-muted);
        text-decoration: underline;
        cursor: pointer;
    }
</style>
