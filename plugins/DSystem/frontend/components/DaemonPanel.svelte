<script>
    import { onMount, onDestroy } from 'svelte';
    import { scopedT } from '@dlabsos/i18n';
    import {
        Alert,
        Badge,
        Button,
        CodeBlock,
        EmptyState,
        Meter,
        Row,
        SectionTitle,
        SegmentedControl,
        Select,
        SettingsList,
        Spinner,
        StatTile,
        StatusDot,
        Muted,
    } from '@dlabsos/ui';
    import RefreshCw from '@lucide/svelte/icons/refresh-cw';
    import RotateCcw from '@lucide/svelte/icons/rotate-ccw';
    import Terminal from '@lucide/svelte/icons/terminal';
    import { daemonStore } from '../stores/daemonStore.js';

    export let ctx;

    const t = scopedT('dsystem');

    let activeTab = 'daemons';
    let restartPending = null;
    let notice = null;

    $: state = $daemonStore;
    $: daemons = state.daemons || [];
    $: summary = state.summary || { total: 0, running: 0, failed: 0, stopped: 0 };
    $: system = state.system || null;
    $: isOnline = state.runnerOnline;

    $: tabOptions = [
        { value: 'daemons', label: $t('daemons.tabDaemons', { count: summary.total }) },
        { value: 'logs', label: $t('daemons.tabLogs') },
        { value: 'metrics', label: $t('daemons.tabMetrics') },
    ];

    $: daemonOptions = daemons.map((d) => ({
        value: d.slug,
        label: `${d.slug} (${d.status})`,
    }));

    onMount(() => {
        daemonStore.startPolling();
    });

    onDestroy(() => {
        daemonStore.stopPolling();
    });

    function handleTabChange(e) {
        activeTab = e.detail;
        if (activeTab === 'logs' && !state.selectedSlug && daemons.length > 0) {
            daemonStore.fetchLogs(daemons[0].slug);
        }
    }

    function openLogs(slug) {
        activeTab = 'logs';
        daemonStore.fetchLogs(slug);
    }

    async function handleRestart(slug) {
        const ok = await ctx.ui.confirm({
            title: $t('daemons.restart'),
            message: $t('daemons.confirmRestart', { slug }),
            confirmLabel: $t('daemons.restart'),
        });
        if (!ok) return;

        restartPending = slug;
        notice = null;
        const res = await daemonStore.restartDaemon(slug, 'Manual restart from DSystem');
        restartPending = null;

        if (res.ok) {
            notice = { variant: 'success', text: $t('daemons.restartOk', { slug }) };
        } else {
            notice = { variant: 'danger', text: res.error || $t('daemons.restartFailed') };
        }
    }

    function statusTone(d) {
        if (d.is_running) return 'success';
        if (d.is_failed) return 'danger';
        return 'warning';
    }

    function dotTone(d) {
        if (d.is_running) return 'online';
        if (d.is_failed) return 'danger';
        return 'warning';
    }

    function daemonDescription(d) {
        const parts = [
            `PID: ${d.pid ?? '-'}`,
            `Up: ${d.uptime_formatted ?? '-'}`,
            `Restarts: ${d.restart_count ?? 0}`,
        ];
        if (d.schedule) parts.push(d.schedule);
        return parts.join(' · ');
    }

    function formatLogLine(line) {
        if (typeof line === 'string') return line;
        if (!line || typeof line !== 'object') return String(line ?? '');
        const ts = line.time ? `[${line.time}] ` : '';
        const stream = line.aliran ? `(${line.aliran}) ` : '';
        const text = line.teks ?? line.text ?? line.message ?? JSON.stringify(line);
        return `${ts}${stream}${text}`;
    }
</script>

<div class="dsys-panel-stack">
    <div class="dsys-daemon-toolbar">
        <div class="dsys-daemon-status">
            <StatusDot status={isOnline ? 'online' : 'offline'} />
            <Badge variant={isOnline ? 'success' : 'danger'}>
                {isOnline ? $t('daemons.runnerOnline') : $t('daemons.runnerOffline')}
            </Badge>
            <Muted>{state.runnerUrl || 'http://127.0.0.1:3034'}</Muted>
        </div>
        <div class="dsys-daemon-actions">
            <SegmentedControl options={tabOptions} bind:value={activeTab} size="sm" on:change={handleTabChange} />
            <Button size="sm" on:click={() => daemonStore.fetchStatus()} disabled={state.loading}>
                <RefreshCw size={13} strokeWidth={2} /> {$t('daemons.refresh')}
            </Button>
        </div>
    </div>

    {#if state.error}
        <Alert variant="danger">{state.error}</Alert>
    {/if}
    {#if notice}
        <Alert variant={notice.variant}>{notice.text}</Alert>
    {/if}

    {#if activeTab === 'daemons'}
        <div class="dsys-stat-grid">
            <StatTile label={$t('daemons.totalUnits')} value={summary.total} />
            <StatTile label={$t('daemons.running')} value={summary.running} tone="success" />
            <StatTile label={$t('daemons.failed')} value={summary.failed} tone={summary.failed > 0 ? 'danger' : 'neutral'} />
            <StatTile label={$t('daemons.stopped')} value={summary.stopped} tone={summary.stopped > 0 ? 'warn' : 'neutral'} />
        </div>

        {#if daemons.length === 0}
            <EmptyState compact>
                {#if !isOnline}
                    {$t('daemons.runnerMissing')} — {$t('daemons.runnerMissingHint', { command: 'php artisan runner:install' })}
                {:else}
                    {$t('daemons.noDaemons')}
                {/if}
            </EmptyState>
        {:else}
            <SettingsList>
                {#each daemons as d (d.slug)}
                    <Row title={d.slug} description={daemonDescription(d)}>
                        <svelte:fragment slot="leading">
                            <StatusDot status={dotTone(d)} />
                        </svelte:fragment>
                        <svelte:fragment slot="badges">
                            <Badge>{d.kind}</Badge>
                            <Badge variant={statusTone(d)}>{String(d.status || '').toUpperCase()}</Badge>
                        </svelte:fragment>
                        <div slot="trailing" class="dsys-row-actions">
                            <Button size="sm" on:click={() => openLogs(d.slug)}>
                                <Terminal size={13} strokeWidth={2} /> {$t('daemons.viewLog')}
                            </Button>
                            <Button
                                size="sm"
                                variant="danger"
                                disabled={restartPending === d.slug}
                                on:click={() => handleRestart(d.slug)}
                            >
                                {#if restartPending === d.slug}
                                    <Spinner size={12} />
                                {:else}
                                    <RotateCcw size={13} strokeWidth={2} />
                                {/if}
                                {$t('daemons.restart')}
                            </Button>
                        </div>
                    </Row>
                {/each}
            </SettingsList>
        {/if}
    {:else if activeTab === 'logs'}
        <div class="dsys-log-bar">
            <div class="dsys-log-select">
                <Muted>{$t('daemons.selectUnit')}</Muted>
                <Select
                    size="sm"
                    options={daemonOptions}
                    value={state.selectedSlug || ''}
                    on:change={(e) => daemonStore.fetchLogs(e.target.value)}
                />
            </div>
            <Button
                size="sm"
                disabled={!state.selectedSlug || state.logsLoading}
                on:click={() => state.selectedSlug && daemonStore.fetchLogs(state.selectedSlug)}
            >
                <RefreshCw size={13} strokeWidth={2} /> {$t('daemons.refreshLogs')}
            </Button>
        </div>

        {#if state.logsLoading}
            <EmptyState compact>{$t('daemons.logsLoading')}</EmptyState>
        {:else if state.logsError}
            <Alert variant="danger">
                {state.logsError.status ? $t('daemons.logsFailed', { status: state.logsError.status }) : state.logsError.message}
            </Alert>
        {:else if state.logs.length === 0}
            <EmptyState compact>{$t('daemons.logsEmpty')}</EmptyState>
        {:else}
            <div class="dsys-log-scroll">
                <CodeBlock code={state.logs.map(formatLogLine).join('\n')} language="log" />
            </div>
        {/if}
    {:else if activeTab === 'metrics'}
        {#if system}
            <SectionTitle text={$t('daemons.tabMetrics')} />
            <SettingsList>
                <Row
                    title={$t('daemons.memory')}
                    description={`${$t('daemons.memoryPeak')}: ${system.memory.peak_formatted} · ${$t('daemons.memoryLimit', { limit: system.memory.limit })}`}
                >
                    <Badge slot="trailing" variant="accent">{system.memory.current_formatted}</Badge>
                </Row>
                <Row
                    title={$t('daemons.disk', { percent: system.disk.used_percent })}
                    description={`${$t('daemons.diskUsed', { value: system.disk.used_formatted })} · ${$t('daemons.diskTotal', { value: system.disk.total_formatted })} (${$t('daemons.diskFree', { free: system.disk.free_formatted })})`}
                >
                    <div slot="trailing" class="dsys-disk-meter">
                        <Meter value={system.disk.used_percent} warnAt={75} dangerAt={90} />
                    </div>
                </Row>
                <Row title={$t('daemons.os')} description={system.os_description} />
                <Row title={$t('daemons.phpVersion')} description={system.php_version} />
                {#if system.load_average}
                    <Row title={$t('daemons.loadAverage')} description={system.load_average.join(' · ')} />
                {/if}
            </SettingsList>
        {:else}
            <EmptyState compact>{$t('daemons.metricsLoading')}</EmptyState>
        {/if}
    {/if}

    <Muted>{$t('daemons.autoRefresh', { seconds: 4 })}</Muted>
</div>

<style>
    .dsys-panel-stack {
        display: flex;
        flex-direction: column;
        gap: 0.85rem;
    }
    .dsys-daemon-toolbar {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 0.6rem;
    }
    .dsys-daemon-status {
        display: flex;
        align-items: center;
        gap: 0.45rem;
        flex-wrap: wrap;
    }
    .dsys-daemon-actions {
        display: flex;
        align-items: center;
        gap: 0.45rem;
        flex-wrap: wrap;
    }
    .dsys-stat-grid {
        display: grid;
        grid-template-columns: repeat(4, minmax(0, 1fr));
        gap: 0.55rem;
    }
    .dsys-row-actions {
        display: flex;
        align-items: center;
        gap: 0.35rem;
    }
    .dsys-log-bar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 0.6rem;
        flex-wrap: wrap;
    }
    .dsys-log-select {
        display: flex;
        align-items: center;
        gap: 0.5rem;
    }
    .dsys-disk-meter {
        width: 8rem;
    }
    .dsys-log-scroll {
        max-height: 22rem;
        overflow-y: auto;
    }
</style>
