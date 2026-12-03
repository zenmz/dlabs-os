<!-- License Center: all entitlements (inactive ones with reasons), running trials, forest freshness and core gate readiness (observation only); runes because the state changes async. -->
<script>
    import { PageHeader, Stack, SectionTitle, Button, DataGrid, StatusText, EmptyState } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';
    import { statusState, statusLabel } from '../../lib/status.js';

    const { store } = useDmarket();
    const t = scopedT('dmarket');

    const COLUMNS = $derived([
        { key: 'license_id', label: $t('lic.colLicense') },
        { key: 'product_id', label: $t('lic.colProduct') },
        { key: 'kind', label: $t('lic.colKind') },
        { key: 'state', label: $t('lic.colStatus') },
        { key: 'reason_code', label: $t('lic.colReason') },
    ]);

    // LicenseFold sentinel: revocation known from the public event, real reason is in a private payload not yet arrived
    const REASON_KEYS = {
        'revoked-feed-only': 'lic.revokedFeedOnly',
    };

    const TRIAL_COLUMNS = $derived([
        { key: 'product_id', label: $t('lic.colProduct') },
        { key: 'state', label: $t('lic.colStatus') },
        { key: 'days_left', label: $t('lic.colLeft') },
    ]);

    const freshness = $derived(store.freshness);
    const gate = $derived(store.gateReadiness);
    const trials = $derived(store.trials ?? []);
    const empty = $derived(store.licenses.length === 0 && trials.length === 0);

    function age(seconds) {
        if (seconds === null || seconds === undefined) return $t('lic.ageNever');
        if (seconds < 3600) return $t('lic.ageMinutes', { n: Math.max(1, Math.round(seconds / 60)) });
        if (seconds < 86400) return $t('lic.ageHours', { n: Math.round(seconds / 3600) });
        return $t('lic.ageDays', { n: Math.round(seconds / 86400) });
    }

    function impactLabel(g) {
        const p = g.would_block?.plugins?.length ?? 0;
        const w = g.would_block?.widgets?.length ?? 0;

        return $t('lic.impact', { plugins: p, widgets: w });
    }

    function refresh() {
        store.loadLicenses();
    }
</script>

<PageHeader title={$t('lic.title')} nav={false}>
    <svelte:fragment slot="actions">
        <Button variant="secondary" icon="rotate-cw" iconOnly title={$t('lic.refresh')} on:click={refresh} />
    </svelte:fragment>
</PageHeader>

<Stack gap={3}>

    {#if freshness}
        <div class="dm-freshness" class:dm-freshness-warn={freshness.stale || freshness.forked}>
            <span>{$t('lic.lastSync', { age: '' })}<strong>{age(freshness.age_seconds)}</strong></span>
            {#if freshness.stale}
                <span class="dm-freshness-note">
                    {$t('lic.stale')}
                </span>
            {/if}
            {#if freshness.forked}
                <span class="dm-freshness-note">
                    {$t('lic.forked', { issuers: freshness.forked_issuers.length, authorities: freshness.forked_authorities.length })}
                </span>
            {/if}
        </div>
    {/if}

    {#if gate}
        <details class="dm-gate">
            <summary class="dm-gate-summary">
                <span>{$t('lic.gateReadiness')} <strong>{gate.armed ? $t('lic.gateArmed') : $t('lic.gateNotArmed')}</strong></span>
                <span class="dm-gate-note">
                    {$t('lic.gateStreak', { streak: gate.healthy_streak_days, observed: gate.observed_days })}
                </span>
            </summary>
            <div class="dm-gate-body">
                <p class="dm-gate-note">
                    {$t('lic.gateImpact', { impact: impactLabel(gate), product: 'dlabsos-core' })}
                </p>
                {#if gate.would_block?.widgets?.length > 0}
                    <p class="dm-gate-note">
                        {$t('lic.gateWidgets', { widgets: gate.would_block.widgets.join(', ') })}
                    </p>
                {/if}
                {#if gate.clock_suspicious}
                    <p class="dm-gate-note">{$t('lic.clock')}</p>
                {/if}
                {#if gate.stale || gate.forked}
                    <p class="dm-gate-note">{$t('lic.notFresh')}</p>
                {/if}
            </div>
        </details>
    {/if}

    {#if empty}
        <EmptyState icon="shield-check" title={$t('lic.emptyTitle')} description={$t('lic.emptyDesc')} />
    {:else}
        {#if store.licenses.length > 0}
            <div class="dm-licenses-grid-wrap">
                <DataGrid columns={COLUMNS} rows={store.licenses}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'state'}
                            <StatusText state={statusState('license', row.state)} text={statusLabel('license', row.state)} />
                        {:else if column.key === 'reason_code'}
                            {REASON_KEYS[row.reason_code] ? $t(REASON_KEYS[row.reason_code]) : (row.reason_code ?? '—')}
                        {:else}
                            {row[column.key]}
                        {/if}
                    </svelte:fragment>
                </DataGrid>
            </div>
        {/if}

        {#if trials.length > 0}
            <h3 class="dm-licenses-subtitle">{$t('lic.trial')}</h3>
            <div class="dm-licenses-grid-wrap">
                <DataGrid columns={TRIAL_COLUMNS} rows={trials}>
                    <svelte:fragment slot="cell" let:row let:column>
                        {#if column.key === 'state'}
                            <StatusText state={statusState('license', row.state)} text={statusLabel('license', row.state)} />
                        {:else if column.key === 'days_left'}
                            {row.days_left === null ? '—' : $t('lic.daysLeft', { n: row.days_left })}
                        {:else}
                            {row[column.key]}
                        {/if}
                    </svelte:fragment>
                </DataGrid>
            </div>
        {/if}
    {/if}
</Stack>

<style>
    @layer dlabsos.components {
        .dm-licenses-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; }
        .dm-licenses-header { display: flex; align-items: center; justify-content: space-between; }
        .dm-licenses-title { margin: 0; font-size: var(--dlabsos-fs-lg); }
        .dm-licenses-subtitle { margin: 0; font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-licenses-grid-wrap { flex: 1; min-height: 0; overflow: auto; }
        .dm-freshness {
            display: flex; flex-direction: column; gap: var(--dlabsos-space-1);
            padding: var(--dlabsos-space-2); border-radius: var(--dlabsos-radius-md);
            border: 1px solid var(--dlabsos-divider); font-size: var(--dlabsos-fs-xs);
        }
        .dm-freshness-warn { border-color: var(--dlabsos-warn); }
        .dm-freshness-note { color: var(--dlabsos-text-muted); }
        .dm-gate {
            padding: var(--dlabsos-space-2); border-radius: var(--dlabsos-radius-md);
            border: 1px solid var(--dlabsos-divider); font-size: var(--dlabsos-fs-xs);
        }
        .dm-gate-summary { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); cursor: pointer; }
        .dm-gate-body { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); margin-top: var(--dlabsos-space-2); }
        .dm-gate-note { margin: 0; color: var(--dlabsos-text-muted); }
    }
</style>
