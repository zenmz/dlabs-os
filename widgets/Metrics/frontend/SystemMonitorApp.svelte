<script>
    import { onMount, onDestroy } from 'svelte';
    import { Toolbar, Stack, Grid, Card, StatTile, Gauge, Chart, Meter, Tabs, Table, Timeline, EmptyState, SegmentedControl, Select, StatusDot, Muted, Skeleton, Sparkline } from '@dlabsos/ui';
    import { metrics, fetchHistory, fetchEvents } from './metricsStore.js';
    import { statusFor, splitBytes, formatBytes, formatRate, formatPct, formatDuration, WARN_PCT, HIGH_PCT } from './metricsFormat.js';

    export let ctx;

    const t = ctx.t;

    const RANGES = ['live', '1h', '24h', '7d'];
    const ALL_IFACES = '__all__';

    let range = 'live';
    let history = [];
    let historyLoading = false;
    let historyError = false;
    let events = [];
    let iface = ALL_IFACES;
    let cpuView = 'total';
    let procView = 'cpu';
    let releaseDetail = null;
    let stopMetrics = null;
    let eventsSeq = 0;
    let eventsTimer = null;
    let requestSeq = 0;

    $: m = $metrics;
    $: cpuStatus = statusFor(m.cpu);
    $: ramStatus = statusFor(m.ram?.pct);
    $: diskStatus = statusFor(m.disk?.pct);
    $: ramUsed = splitBytes(m.ram?.used);
    $: diskUsed = splitBytes(m.disk?.used);
    $: live = range === 'live';

    $: rangeOptions = RANGES.map((value) => ({ value, label: $t(`metrics.range.${value}`) }));
    $: ifaceOptions = [{ value: ALL_IFACES, label: $t('metrics.allInterfaces') }, ...m.ifaces.map((i) => ({ value: i.name, label: i.name }))];
    $: if (iface !== ALL_IFACES && m.ifaces.length && !m.ifaces.some((i) => i.name === iface)) iface = ALL_IFACES;

    const zip = (ts, values) => ts.map((x, i) => [x, values[i] ?? null]);
    const col = (rows, pick) => rows.map((r) => [r.ts * 1000, pick(r) ?? null]);
    // buckets from before swap/network were recorded plot as gaps, not zeros
    const recorded = (pick) => (r) => (r.legacy ? null : pick(r));

    $: cpuSeries = live
        ? [{ name: 'CPU', data: zip(m.trend.ts, m.trend.cpu) }]
        : [{ name: $t('metrics.average'), data: col(history, (r) => r.cpu_pct) }, { name: $t('metrics.peak'), data: col(history, (r) => r.cpu_max) }];
    // fixed 60-slot window filled from the right, so a fresh chart grows in from the edge instead of stretching
    const padTrend = (values = []) => [...Array(Math.max(0, 60 - values.length)).fill(null), ...values];
    const coreTone = (pct) => ({ warn: 'warn', danger: 'danger' })[statusFor(pct).tone] ?? 'info';
    const toGB = (bytes) => (bytes === null || bytes === undefined ? null : Math.round((bytes / 1024 ** 3) * 100) / 100);
    $: memSeries = live
        ? [{ name: 'RAM', data: zip(m.trend.ts, m.trend.ramUsed.map(toGB)) }, { name: 'Swap', data: zip(m.trend.ts, m.trend.swapUsed.map(toGB)) }]
        : [{ name: 'RAM', data: col(history, (r) => toGB(r.ram?.used)) }, { name: 'Swap', data: col(history, recorded((r) => toGB(r.swap?.used))) }];
    // y-axis tops out at the larger of physical RAM and swap; a primitive, so memOptions is rebuilt only when a total changes
    $: memMaxGB = Math.ceil(Math.max(toGB(m.ram?.total) ?? 0, toGB(m.swap?.total) ?? 0)) || undefined;
    $: memOptions = gbOptions(memMaxGB);
    $: diskSeries = live
        ? [{ name: $t('metrics.storage'), data: zip(m.trend.ts, m.trend.disk) }]
        : [{ name: $t('metrics.storage'), data: col(history, (r) => r.disk?.pct) }];
    $: ifaceTrend = iface === ALL_IFACES ? null : m.ifaceTrend[iface];
    $: netSeries = live
        ? [
              { name: $t('metrics.download'), data: zip(m.trend.ts, ifaceTrend ? ifaceTrend.rx : m.trend.rx) },
              { name: $t('metrics.upload'), data: zip(m.trend.ts, ifaceTrend ? ifaceTrend.tx : m.trend.tx) },
          ]
        : [{ name: $t('metrics.download'), data: col(history, recorded((r) => r.net?.rx_bps)) }, { name: $t('metrics.upload'), data: col(history, recorded((r) => r.net?.tx_bps)) }];
    $: selectedNet = iface === ALL_IFACES ? m.net : m.ifaces.find((i) => i.name === iface) ?? m.net;

    // stable option objects so a live tick takes Chart's updateSeries path instead of a full rebuild
    const pctOptions = {
        yaxis: { min: 0, max: 100, tickAmount: 4, labels: { formatter: (v) => `${Math.round(v)}%` } },
        tooltip: { y: { formatter: (v) => (v === null || v === undefined ? '—' : `${v.toFixed(1)}%`) } },
        legend: { show: true, position: 'top', horizontalAlign: 'right' },
    };
    const diskOptions = {
        yaxis: { min: 0, max: 100, tickAmount: 4, labels: { formatter: (v) => `${Math.round(v)}%` } },
        tooltip: { y: { formatter: (v) => (v === null || v === undefined ? '—' : `${v.toFixed(1)}%`) } },
        legend: { show: false },
    };
    function gbOptions(maxGB) {
        return {
            yaxis: { min: 0, max: maxGB, tickAmount: 4, labels: { formatter: (v) => `${v.toFixed(Number.isInteger(v) ? 0 : 1)} GB` } },
            tooltip: { y: { formatter: (v) => (v === null || v === undefined ? '—' : `${v.toFixed(2)} GB`) } },
            legend: { show: true, position: 'top', horizontalAlign: 'right' },
        };
    }
    const rateOptions = {
        yaxis: { min: 0, tickAmount: 4, labels: { formatter: (v) => formatRate(v) } },
        tooltip: { y: { formatter: (v) => (v === null || v === undefined ? '—' : formatRate(v)) } },
        legend: { show: true, position: 'top', horizontalAlign: 'right' },
    };

    $: cpuTabs = [{ value: 'total', label: $t('metrics.total') }, { value: 'cores', label: $t('metrics.perCore'), badge: m.cores ?? undefined }];
    $: procTabs = [{ value: 'cpu', label: 'CPU' }, { value: 'mem', label: $t('metrics.memory') }];
    $: procColumns = [
        { key: 'name', label: $t('metrics.process') },
        { key: 'pid', label: 'PID', align: 'right', width: '5rem' },
        { key: 'cpu', label: 'CPU', align: 'right', width: '5rem' },
        { key: 'rss', label: $t('metrics.memory'), align: 'right', width: '6rem' },
    ];
    $: procRows = (procView === 'cpu' ? m.procs?.by_cpu : m.procs?.by_mem)?.map((p) => ({ ...p, cpu: `${formatPct(p.cpu_pct, 1)}%`, rss: formatBytes(p.rss) })) ?? [];

    $: eventItems = events.map((ev) => {
        const ongoing = ev.ended_at === null;
        const end = ongoing ? Date.now() / 1000 : ev.ended_at;
        return {
            title: $t('metrics.eventTitle', { metric: metricLabel(ev.metric, $t), threshold: Math.round(ev.threshold) }),
            time: formatTime(ev.started_at),
            variant: ongoing ? 'danger' : 'default',
            description: ongoing
                ? $t('metrics.eventOngoing', { peak: formatPct(ev.peak), duration: formatDuration(end - ev.started_at) })
                : $t('metrics.eventEnded', { peak: formatPct(ev.peak), duration: formatDuration(end - ev.started_at) }),
        };
    });

    function metricLabel(metric, tr) {
        return { cpu: 'CPU', ram: 'RAM', swap: 'Swap', disk: tr('metrics.storage') }[metric] ?? metric;
    }

    function formatTime(unix) {
        const d = new Date(unix * 1000);
        const sameDay = d.toDateString() === new Date().toDateString();
        return sameDay ? d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }) : d.toLocaleString([], { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
    }

    function loadHistory(r) {
        if (r === 'live') return;
        const seq = ++requestSeq;
        historyLoading = true;
        historyError = false;
        fetchHistory(r)
            .then((rows) => {
                if (seq === requestSeq) history = rows;
            })
            .catch(() => {
                if (seq === requestSeq) historyError = true;
            })
            .finally(() => {
                if (seq === requestSeq) historyLoading = false;
            });
    }

    function loadEvents() {
        const seq = ++eventsSeq;
        // read `range` directly: the reactive `live` is only recomputed after this handler returns
        fetchEvents(range === 'live' ? '24h' : range)
            .then((rows) => {
                if (seq === eventsSeq) events = rows;
            })
            .catch(() => {});
    }

    function onRange(e) {
        range = e.detail;
        history = [];
        loadHistory(range);
        loadEvents();
    }

    $: updated = m.updatedAt ? new Date(m.updatedAt * 1000).toLocaleTimeString() : null;
    $: ctx.window?.setStatus({
        state: m.online ? 'idle' : 'failed',
        left: [m.online ? $t('metrics.live') : { text: $t('metrics.offline'), tone: 'danger' }, updated && { text: $t('metrics.updatedAt', { time: updated }), tone: 'dim' }],
        right: [m.procs && { text: $t('metrics.processCount', { count: m.procs.count }), tone: 'dim' }, m.intervalMs && { text: $t('metrics.interval', { secs: m.intervalMs / 1000 }), tone: 'dim' }],
    });

    onMount(() => {
        stopMetrics = metrics.start();
        releaseDetail = metrics.requestDetail();
        loadEvents();
        eventsTimer = setInterval(loadEvents, 30000);
    });

    onDestroy(() => {
        releaseDetail?.();
        stopMetrics?.();
        clearInterval(eventsTimer);
    });
</script>

<Stack fill gap={0}>
    <Toolbar divider windowBar>
        <StatusDot state={m.online ? 'success' : 'danger'} pulse={m.online} />
        <Muted>{m.model ?? $t('metrics.detectingCpu')}{m.cores ? ` · ${$t('metrics.cores', { count: m.cores })}` : ''}</Muted>
        <svelte:fragment slot="end">
            <SegmentedControl options={rangeOptions} value={range} on:change={onRange} />
        </svelte:fragment>
    </Toolbar>

    <Stack scroll fill pad={4} gap={4} surface="grouped">
        <Grid cols="auto" min="13rem" gap={3}>
            <StatTile label="CPU" value={formatPct(m.cpu)} unit="%" tone={cpuStatus.tone} caption={$t(cpuStatus.labelKey)}>
                <Gauge slot="aside" value={m.cpu} warnAt={WARN_PCT} dangerAt={HIGH_PCT} label="CPU" />
            </StatTile>
            <StatTile label={$t('metrics.memory')} value={ramUsed.value} unit={ramUsed.unit} tone={ramStatus.tone} caption={m.ram ? $t('metrics.ofTotalSwap', { total: formatBytes(m.ram.total), swap: formatBytes(m.swap?.used) }) : $t('metrics.status.waiting')}>
                <Gauge slot="aside" value={m.ram?.pct ?? null} warnAt={WARN_PCT} dangerAt={HIGH_PCT} label="RAM" />
            </StatTile>
            <StatTile label={$t('metrics.storage')} value={diskUsed.value} unit={diskUsed.unit} tone={diskStatus.tone} caption={m.disk ? $t('metrics.ofTotalFree', { total: formatBytes(m.disk.total), free: formatBytes(m.disk.total - m.disk.used) }) : $t('metrics.status.waiting')}>
                <Gauge slot="aside" value={m.disk?.pct ?? null} warnAt={WARN_PCT} dangerAt={HIGH_PCT} label={$t('metrics.storage')} />
            </StatTile>
            <StatTile label={$t('metrics.network')} caption={`↑ ${formatRate(m.net?.tx_bps)}`}>
                ↓ {formatRate(m.net?.rx_bps)}
            </StatTile>
        </Grid>

        <Grid cols="auto" min="22rem" gap={4}>
            <Card>
                <Stack slot="header" direction="row" align="center" justify="space-between" gap={3}>
                    <span>CPU</span>
                    <Tabs tabs={cpuTabs} bind:active={cpuView} variant="pills" />
                </Stack>
                {#if cpuView === 'total'}
                    {#if !live && historyLoading && history.length === 0}
                        <Skeleton height="200px" />
                    {:else}
                        <Chart type="area" series={cpuSeries} height={200} options={pctOptions} timeSeries {live} />
                    {/if}
                {:else if m.perCpu.length}
                    <!-- one 60 s area chart per logical core, Task Manager style; Sparkline keeps 8–32 live charts cheap -->
                    <Grid cols="auto" min="7.5rem" gap={2}>
                        {#each m.perCpu as pct, i (i)}
                            <StatTile label={$t('metrics.core', { n: i })} value={formatPct(pct)} unit="%" tone={statusFor(pct).tone}>
                                <Sparkline slot="chart" data={padTrend(m.coreTrend[i])} min={0} max={100} tone={coreTone(pct)} height="3rem" />
                            </StatTile>
                        {/each}
                    </Grid>
                {:else}
                    <EmptyState compact title={$t('metrics.waitingPerCore')} />
                {/if}
            </Card>

            <Card title={$t('metrics.memory')}>
                {#if !live && historyLoading && history.length === 0}
                    <Skeleton height="200px" />
                {:else}
                    <Chart type="line" series={memSeries} height={200} options={memOptions} timeSeries {live} />
                {/if}
            </Card>

            <Card title={$t('metrics.storage')}>
                <Stack gap={3}>
                    <Meter
                        segments={m.disk ? [
                            { value: Math.round(m.disk.used / 1024 ** 3), tone: diskStatus.tone === 'success' ? 'info' : diskStatus.tone, label: `${$t('metrics.used')} (GB)` },
                            { value: Math.round((m.disk.total - m.disk.used) / 1024 ** 3), tone: 'neutral', label: `${$t('metrics.available')} (GB)` },
                        ] : null}
                        value={0}
                        max={0}
                    />
                    <Stack direction="row" justify="space-between" wrap>
                        <Muted>{m.disk ? `${formatBytes(m.disk.used)} ${$t('metrics.used')}` : '—'}</Muted>
                        <Muted>{m.disk ? `${formatBytes(m.disk.total - m.disk.used)} ${$t('metrics.available')}` : '—'}</Muted>
                    </Stack>
                    {#if !live && historyLoading && history.length === 0}
                        <Skeleton height="140px" />
                    {:else}
                        <Chart type="area" series={diskSeries} height={140} options={diskOptions} timeSeries {live} />
                    {/if}
                </Stack>
            </Card>

            <Card>
                <Stack slot="header" direction="row" align="center" justify="space-between" gap={3}>
                    <span>{$t('metrics.network')}</span>
                    {#if live}
                        <Select options={ifaceOptions} bind:value={iface} aria-label={$t('metrics.interface')} />
                    {:else}
                        <Muted>{$t('metrics.allInterfaces')}</Muted>
                    {/if}
                </Stack>
                <Stack gap={3}>
                    <Stack direction="row" justify="space-between" wrap>
                        <Muted>↓ {formatRate(selectedNet?.rx_bps)} · ↑ {formatRate(selectedNet?.tx_bps)}</Muted>
                        <Muted>{$t('metrics.sinceBoot', { rx: formatBytes(selectedNet?.rx_total), tx: formatBytes(selectedNet?.tx_total) })}</Muted>
                    </Stack>
                    {#if !live && historyLoading && history.length === 0}
                        <Skeleton height="180px" />
                    {:else}
                        <Chart type="area" series={netSeries} height={180} options={rateOptions} timeSeries {live} />
                    {/if}
                </Stack>
            </Card>

            <Card flush>
                <Stack slot="header" direction="row" align="center" justify="space-between" gap={3}>
                    <span>{$t('metrics.topProcesses')}</span>
                    <Tabs tabs={procTabs} bind:active={procView} variant="pills" />
                </Stack>
                <Table columns={procColumns} rows={procRows} rowKey="pid">
                    <svelte:fragment slot="empty">
                        <EmptyState compact title={m.procsSupported === false ? $t('metrics.processesUnsupported') : $t('metrics.waitingProcesses')} />
                    </svelte:fragment>
                </Table>
            </Card>

            <Card title={$t('metrics.events')}>
                {#if eventItems.length}
                    <Timeline items={eventItems} />
                {:else}
                    <EmptyState icon="circle-check" title={$t('metrics.noEvents')} description={$t('metrics.noEventsHint', { cpu: HIGH_PCT })} />
                {/if}
            </Card>
        </Grid>

        {#if historyError && !live}
            <Muted>{$t('metrics.historyFailed')}</Muted>
        {/if}
    </Stack>
</Stack>
