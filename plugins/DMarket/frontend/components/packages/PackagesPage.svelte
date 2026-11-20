<!--
  Packages & Installation: the license grants usage, this page is about the bytes (an active license with bytes not yet arrived is normal, not an error).
  Runes because everything changes async. No pause/cancel button: the blob kernel has no resume and `POST /blobs/pull` is one blocking call.
-->
<script>
    import { onMount } from 'svelte';
    import { Button, Card, EmptyState, Muted, StatusText } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';

    const { ctx, store } = useDmarket();
    const t = scopedT('dmarket');

    // store only the pointer (product_id), not a row copy, or the panel freezes on stale data after a reload
    let selectedId = $state(null);

    /** release_id whose detail is actually held in the store. */
    let detailFor = $state(null);

    const rows = $derived(
        store.packages.map((p) => ({
            ...p,
            release_id: p.release?.release_id ?? null,
            version: p.release?.version ?? '—',
            size: fmtSize(p.release?.artifact_size),
        })),
    );

    const selected = $derived(rows.find((r) => r.product_id === selectedId) ?? null);

    // detail is used only when it belongs to the selected row
    const detail = $derived(detailFor && detailFor === selected?.release_id ? store.packageDetail : null);
    const busy = $derived(store.packageBusy);
    const rebuild = $derived(store.rebuild);

    function fmtSize(bytes) {
        if (!bytes) return '—';
        const mb = bytes / (1024 * 1024);
        return mb >= 1 ? `${mb.toFixed(1)} MB` : `${Math.round(bytes / 1024)} KB`;
    }

    /** Row status; order matters: publisher withdrawal wins, then missing release, then byte state. */
    function rowStatus(p) {
        if (p.withdrawn) return { state: 'danger', text: $t('pkg.statusWithdrawn') };
        if (!p.has_release) return { state: 'neutral', text: $t('pkg.statusNoRelease') };
        if (p.byte_ready) return { state: 'success', text: $t('pkg.statusReady') };
        if (p.delivery?.state === 'failed') return { state: 'warn', text: $t('pkg.statusNotObtained') };
        return { state: 'neutral', text: $t('pkg.statusWaiting') };
    }

    // ordering guard: a fast A-then-B click can land A's response after B's, so responses not from the latest request are dropped
    let lastRequest = 0;

    async function select(row) {
        selectedId = row.product_id;
        if (!row.release_id) return;

        const seq = ++lastRequest;
        const result = await store.loadPackageDetail(row.release_id);
        if (seq !== lastRequest) return;

        detailFor = result ? row.release_id : null;
    }

    function refresh() {
        store.loadPackages();
        store.loadRebuild();
        if (selected?.release_id) select(selected);
    }

    async function fetchBytes() {
        if (!selected?.release_id) return;
        await store.fetchPackage(selected.release_id);
    }

    async function install() {
        if (!selected?.release_id) return;

        const ok = await ctx.ui.confirm({
            message: $t('pkg.installConfirm', { product: selected.product_id, version: selected.version }),
            confirmLabel: $t('pkg.installLabel'),
        });
        if (!ok) return;

        await store.installPackage(selected.release_id);
        refresh();
    }

    onMount(() => {
        store.loadPackages();
        store.loadRebuild();

        // rebuild status is written by a worker job, so poll while queued/running
        const timer = setInterval(() => {
            if (['queued', 'running'].includes(store.rebuild?.state)) store.loadRebuild();
        }, 2000);

        return () => clearInterval(timer);
    });
</script>

<div class="dm-pkg-page">
    <div class="dm-pkg-head">
        <h2 class="dm-pkg-title">{$t('pkg.title')}</h2>
        <Button variant="ghost" size="sm" icon="rotate-cw" iconOnly title={$t('pkg.reload')} on:click={refresh} />
    </div>

    {#if rebuild && ['queued', 'running'].includes(rebuild.state)}
        <Card title={$t('pkg.applying')}>
            <Muted text={`${rebuild.step ?? $t('pkg.waitingWorker')} (${rebuild.index ?? 0}/${rebuild.total ?? 0})`} />
        </Card>
    {/if}

    {#if rows.length === 0}
        <EmptyState
            icon="package"
            title={$t('pkg.emptyTitle')}
            description={$t('pkg.emptyDesc')}
        />
    {:else}
        <!-- button list instead of <DataGrid>: rows must be clickable and DataGrid has no row event -->
        <div class="dm-pkg-list">
            <div class="dm-pkg-row dm-pkg-head-row">
                <span>{$t('pkg.colProduct')}</span><span>{$t('pkg.colVersion')}</span><span>{$t('pkg.colSize')}</span><span>{$t('pkg.colStatus')}</span>
            </div>
            {#each rows as row (row.product_id)}
                <button
                    type="button"
                    class="dm-pkg-row"
                    class:is-selected={selectedId === row.product_id}
                    on:click={() => select(row)}
                >
                    <span>{row.product_id}</span>
                    <span>{row.version}</span>
                    <span>{row.size}</span>
                    <span><StatusText state={rowStatus(row).state} text={rowStatus(row).text} /></span>
                </button>
            {/each}
        </div>
    {/if}

    {#if selected}
        <Card title={`${selected.product_id} ${selected.version}`}>
            {#if !selected.has_release}
                <Muted
                    as="p"
                    text={$t('pkg.noRelease')}
                />
            {:else}
                <dl class="dm-pkg-facts">
                    <dt>artifact_format</dt>
                    <dd>{detail?.release?.artifact_format ?? selected.release?.artifact_format ?? '—'}</dd>
                    <dt>platform</dt>
                    <dd>{detail?.release?.platform ?? selected.release?.platform ?? '—'}</dd>
                    <dt>artifact_sha256</dt>
                    <dd class="dm-pkg-hash">{selected.release?.artifact_hash ?? '—'}</dd>
                </dl>

                {#if selected.withdrawn}
                    <p class="dm-pkg-warn">{$t('pkg.withdrawn')}</p>
                {:else if detail?.verified}
                    <p class="dm-pkg-ok">{$t('pkg.verified')}</p>
                {:else if detail && !detail.byte_ready}
                    <p class="dm-pkg-wait">{$t('pkg.noBytes')}</p>
                {:else if detail}
                    <p class="dm-pkg-warn">{$t('pkg.rejected', { reason: detail.verify_reason })}</p>
                {/if}

                {#if selected.delivery?.attempts?.length}
                    <ul class="dm-pkg-attempts">
                        {#each selected.delivery.attempts as attempt, i (i)}
                            <li>{attempt}</li>
                        {/each}
                    </ul>
                {/if}

                <div class="dm-pkg-actions">
                    <Button size="sm" disabled={!!busy} on:click={fetchBytes}>
                        {busy === selected.release_id ? $t('pkg.fetching') : $t('pkg.fetch')}
                    </Button>
                    <Button size="sm" variant="primary" disabled={!detail?.installable || !!busy} on:click={install}>
                        Install
                    </Button>
                </div>
            {/if}
        </Card>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dm-pkg-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dm-pkg-head { display: flex; align-items: center; justify-content: space-between; }
        .dm-pkg-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dm-pkg-list { border: 1px solid var(--dlabsos-divider); border-radius: var(--dlabsos-radius-md); overflow: auto; }
        .dm-pkg-row {
            display: grid;
            grid-template-columns: 1fr 7rem 7rem 12rem;
            gap: var(--dlabsos-space-2);
            align-items: center;
            width: 100%;
            text-align: left;
            padding: 0.35rem var(--dlabsos-space-2);
            background: none;
            border: 0;
            border-bottom: 1px solid var(--dlabsos-divider);
            color: inherit;
            font: inherit;
            font-size: var(--dlabsos-fs-xs);
            cursor: pointer;
        }
        .dm-pkg-head-row { color: var(--dlabsos-text-muted); cursor: default; }
        .dm-pkg-row:last-child { border-bottom: 0; }
        .dm-pkg-row.is-selected { background: var(--dlabsos-surface-soft, rgba(127, 127, 127, 0.12)); }
        .dm-pkg-facts { display: grid; grid-template-columns: 10rem 1fr; gap: 0.2rem 0.75rem; margin: 0 0 var(--dlabsos-space-2); font-size: var(--dlabsos-fs-xs); }
        .dm-pkg-facts dt { color: var(--dlabsos-text-muted); }
        .dm-pkg-facts dd { margin: 0; }
        .dm-pkg-hash { font-family: var(--dlabsos-font-mono, monospace); word-break: break-all; }
        .dm-pkg-ok { color: var(--dlabsos-success); font-size: var(--dlabsos-fs-xs); margin: 0 0 var(--dlabsos-space-2); }
        .dm-pkg-warn { color: var(--dlabsos-danger); font-size: var(--dlabsos-fs-xs); margin: 0 0 var(--dlabsos-space-2); }
        .dm-pkg-wait { color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); margin: 0 0 var(--dlabsos-space-2); }
        .dm-pkg-attempts { margin: 0 0 var(--dlabsos-space-2); padding-left: 1.1rem; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); }
        .dm-pkg-actions { display: flex; gap: var(--dlabsos-space-2); }
    }
</style>
