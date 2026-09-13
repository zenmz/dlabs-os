<script>
    import { onMount } from 'svelte';
    import { scopedT } from '@dlabsos/i18n';
    import { SettingsList, Row, Badge, EmptyState, Button } from '@dlabsos/ui';
    import RefreshCw from '@lucide/svelte/icons/refresh-cw';

    const t = scopedT('dsystem');

    let loading = true;
    let error = '';
    let status = null;

    $: entitlements = status?.entitlements ?? [];
    $: freshness = status?.freshness ?? null;

    onMount(load);

    async function load() {
        loading = true;
        error = '';
        try {
            // Endpoint core, bukan milik DSystem — jadi path absolut, bukan lewat apiBase.
            const res = await fetch('/api/licenses/status', { headers: { Accept: 'application/json' } });
            if (!res.ok) throw new Error(`${res.status}`);
            status = await res.json();
        } catch (e) {
            error = $t('license.loadFailed', { error: e.message });
        } finally {
            loading = false;
        }
    }

    function stateVariant(state) {
        if (state === 'active') return 'success';
        if (state === 'expired' || state === 'revoked') return 'danger';
        return 'warning';
    }

    function expiry(seconds) {
        if (!seconds) return $t('license.noExpiry');
        return new Date(seconds * 1000).toLocaleString();
    }

    function age(seconds) {
        if (seconds === null || seconds === undefined) return $t('license.neverSynced');
        const days = Math.floor(seconds / 86400);
        if (days >= 1) return $t('license.ageDays', { count: days });
        return $t('license.ageHours', { count: Math.floor(seconds / 3600) });
    }
</script>

<header class="dsys-header">
    <h2>{$t('nav.license')}</h2>
    <Button variant="ghost" icon={RefreshCw} on:click={load}>{$t('license.reload')}</Button>
</header>

{#if error}
    <div class="dsys-error">{error}</div>
{/if}

{#if loading}
    <EmptyState compact>{$t('common.loading')}</EmptyState>
{:else if status}
    <SettingsList>
        <Row title={$t('license.gateTitle')} description={$t('license.gateDescription')}>
            <svelte:fragment slot="trailing">
                <Badge variant={status.core_gate ? 'success' : 'warning'}>
                    {$t(status.core_gate ? 'license.gateArmed' : 'license.gateDisarmed')}
                </Badge>
            </svelte:fragment>
        </Row>
        <Row title={$t('license.freshnessTitle')} description={`${age(freshness?.age_seconds)} · ${$t('license.freshnessDescription', { hours: Math.round((freshness?.stale_after_seconds ?? 0) / 3600) })}`}>
            <svelte:fragment slot="trailing">
                <Badge variant={freshness?.stale ? 'warning' : 'success'}>
                    {$t(freshness?.stale ? 'license.stale' : 'license.fresh')}
                </Badge>
            </svelte:fragment>
        </Row>
        {#if freshness?.forked}
            <Row title={$t('license.forkedTitle')} description={$t('license.forkedDescription')}>
                <svelte:fragment slot="trailing">
                    <Badge variant="danger">{$t('license.forked')}</Badge>
                </svelte:fragment>
            </Row>
        {/if}
        <Row title={$t('license.forestTitle')} description={$t('license.forestCounts', {
            issuerValid: status.issuer_events_valid,
            issuerQuarantined: status.issuer_events_quarantined,
            authorityValid: status.authority_events_valid,
            authorityQuarantined: status.authority_events_quarantined,
        })} />
    </SettingsList>

    <h3 class="dsys-lic-subheading">{$t('license.entitlementsHeading')}</h3>
    {#if entitlements.length === 0}
        <EmptyState compact>{$t('license.entitlementsEmpty')}</EmptyState>
    {:else}
        <SettingsList>
            {#each entitlements as ent (ent.license_id)}
                <Row title={ent.product_id} description={$t('license.entitlementExpiry', { expiry: expiry(ent.effective_expiry) })}>
                    <svelte:fragment slot="badges">
                        <span class="dsys-lic-note">{ent.kind}</span>
                        {#if ent.reason_code}<span class="dsys-lic-note">{ent.reason_code}</span>{/if}
                    </svelte:fragment>
                    <svelte:fragment slot="trailing">
                        <Badge variant={stateVariant(ent.state)}>{ent.state}</Badge>
                    </svelte:fragment>
                </Row>
            {/each}
        </SettingsList>
    {/if}

    <p class="dsys-lic-footnote">{$t('license.statusSideEffect')}</p>
{/if}

<style>
    .dsys-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        margin-bottom: 0.6rem;
    }

    .dsys-lic-subheading {
        margin: 1.1rem 0 0.5rem;
        font-size: 0.95rem;
    }

    .dsys-lic-note {
        font-family: var(--dlabsos-font-mono, monospace);
        font-size: 0.78rem;
        opacity: 0.7;
    }

    .dsys-lic-footnote {
        margin-top: 0.9rem;
        font-size: 0.78rem;
        opacity: 0.65;
    }

    .dsys-error {
        color: var(--dlabsos-color-danger, crimson);
        margin-bottom: 0.6rem;
    }
</style>
