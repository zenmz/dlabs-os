<script>
    import { onDestroy } from 'svelte';
    import { t } from '@dlabsos/i18n';
    import { systemHealthStore } from './systemHealthStore.js';
    import { activityState } from './activityStore.js';

    let activeTab = 'daemons'; // 'daemons' | 'logs' | 'metrics'
    let restartPending = null;
    let restartSuccessMsg = null;
    let restartErrMsg = null;

    $: state = $systemHealthStore;
    $: daemons = state.daemons || [];
    $: summary = state.summary || { total: 0, running: 0, failed: 0, stopped: 0 };
    $: system = state.system || null;
    $: isOnline = state.runnerOnline;

    function handleTabChange(tab) {
        activeTab = tab;
        if (tab === 'logs' && !state.selectedSlug && daemons.length > 0) {
            systemHealthStore.fetchLogs(daemons[0].slug);
        }
    }

    function handleSelectDaemonForLogs(slug) {
        activeTab = 'logs';
        systemHealthStore.fetchLogs(slug);
    }

    async function handleRestart(slug) {
        // dialogStore.confirmFor needs a windowId; this modal is a fixed overlay without a window.
        if (!confirm($t('daemonHealth.confirmRestart', { slug }))) {
            return;
        }

        restartPending = slug;
        restartSuccessMsg = null;
        restartErrMsg = null;

        const res = await systemHealthStore.restartDaemon(slug, 'Restart manual dari Desktop System Health UI');
        restartPending = null;

        if (res.ok) {
            restartSuccessMsg = $t('daemonHealth.restartOk', { slug });
            setTimeout(() => { restartSuccessMsg = null; }, 4000);
        } else {
            restartErrMsg = res.error || $t('daemonHealth.restartFailed');
            setTimeout(() => { restartErrMsg = null; }, 5000);
        }
    }

    function openAuditTrail() {
        activityState.openModal();
    }

    onDestroy(() => {
        systemHealthStore.closeModal();
    });
</script>

{#if state.isModalOpen}
    <div class="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 backdrop-blur-sm animate-fade-in" role="dialog" aria-modal="true">
        <div class="relative w-full max-w-4xl max-h-[90vh] flex flex-col bg-slate-900 border border-slate-700/80 rounded-2xl shadow-2xl text-slate-100 overflow-hidden">
            <!-- Modal Header -->
            <div class="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-900/90">
                <div class="flex items-center gap-3">
                    <div class="flex items-center justify-center w-10 h-10 rounded-xl bg-indigo-500/10 text-indigo-400 border border-indigo-500/20">
                        <svg class="w-5 h-5" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M13 10V3L4 14h7v7l9-11h-7z" />
                        </svg>
                    </div>
                    <div>
                        <div class="flex items-center gap-2">
                            <h2 class="text-base font-semibold text-slate-100">{$t('daemonHealth.title')}</h2>
                            <span class="inline-flex items-center gap-1.5 px-2 py-0.5 text-xs font-medium rounded-full {isOnline ? 'bg-emerald-500/10 text-emerald-400 border border-emerald-500/20' : 'bg-rose-500/10 text-rose-400 border border-rose-500/20'}">
                                <span class="w-1.5 h-1.5 rounded-full {isOnline ? 'bg-emerald-400 animate-pulse' : 'bg-rose-400'}"></span>
                                {isOnline ? $t('daemonHealth.runnerOnline') : $t('daemonHealth.runnerOffline')}
                            </span>
                        </div>
                        <p class="text-xs text-slate-400">{$t('daemonHealth.subtitle')}</p>
                    </div>
                </div>

                <div class="flex items-center gap-2">
                    <button
                        type="button"
                        class="px-2.5 py-1 text-xs font-medium text-slate-300 hover:text-white bg-slate-800 hover:bg-slate-700 rounded-lg border border-slate-700 transition"
                        on:click={openAuditTrail}
                        title={$t('daemonHealth.auditTrailTitle')}
                    >
                        ⏱️ {$t('daemonHealth.auditTrail')}
                    </button>
                    <button
                        type="button"
                        class="p-2 text-slate-400 hover:text-slate-200 hover:bg-slate-800 rounded-lg transition"
                        on:click={() => systemHealthStore.fetchStatus()}
                        title={$t('daemonHealth.refresh')}
                    >
                        <svg class="w-4 h-4 {state.loading ? 'animate-spin text-indigo-400' : ''}" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15" />
                        </svg>
                    </button>
                    <button
                        type="button"
                        class="p-2 text-slate-400 hover:text-slate-200 hover:bg-slate-800 rounded-lg transition"
                        on:click={() => systemHealthStore.closeModal()}
                        aria-label={$t('daemonHealth.close')}
                    >
                        <svg class="w-4 h-4" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                            <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
                        </svg>
                    </button>
                </div>
            </div>

            <!-- Toast Messages -->
            {#if restartSuccessMsg}
                <div class="px-6 py-2 bg-emerald-500/10 border-b border-emerald-500/20 text-emerald-400 text-xs flex items-center gap-2">
                    <span>✓</span> {restartSuccessMsg}
                </div>
            {/if}
            {#if restartErrMsg}
                <div class="px-6 py-2 bg-rose-500/10 border-b border-rose-500/20 text-rose-400 text-xs flex items-center gap-2">
                    <span>✗</span> {restartErrMsg}
                </div>
            {/if}

            <!-- Navigation Tabs -->
            <div class="flex items-center gap-1 px-6 pt-3 border-b border-slate-800 bg-slate-900/40">
                <button
                    type="button"
                    class="px-4 py-2 text-xs font-medium border-b-2 transition {activeTab === 'daemons' ? 'border-indigo-500 text-indigo-400 font-semibold' : 'border-transparent text-slate-400 hover:text-slate-200'}"
                    on:click={() => handleTabChange('daemons')}
                >
                    {$t('daemonHealth.tabDaemons', { count: summary.total })}
                </button>
                <button
                    type="button"
                    class="px-4 py-2 text-xs font-medium border-b-2 transition {activeTab === 'logs' ? 'border-indigo-500 text-indigo-400 font-semibold' : 'border-transparent text-slate-400 hover:text-slate-200'}"
                    on:click={() => handleTabChange('logs')}
                >
                    {$t('daemonHealth.tabLogs')} {state.selectedSlug ? `(${state.selectedSlug})` : ''}
                </button>
                <button
                    type="button"
                    class="px-4 py-2 text-xs font-medium border-b-2 transition {activeTab === 'metrics' ? 'border-indigo-500 text-indigo-400 font-semibold' : 'border-transparent text-slate-400 hover:text-slate-200'}"
                    on:click={() => handleTabChange('metrics')}
                >
                    {$t('daemonHealth.tabMetrics')}
                </button>
            </div>

            <!-- Modal Body Content -->
            <div class="flex-1 overflow-y-auto p-6 space-y-4">
                {#if activeTab === 'daemons'}
                    <!-- Summary Stats Bar -->
                    <div class="grid grid-cols-4 gap-3">
                        <div class="p-3 bg-slate-800/50 border border-slate-700/50 rounded-xl">
                            <span class="text-xs text-slate-400">{$t('daemonHealth.totalUnits')}</span>
                            <div class="text-lg font-bold text-slate-200">{summary.total}</div>
                        </div>
                        <div class="p-3 bg-slate-800/50 border border-slate-700/50 rounded-xl">
                            <span class="text-xs text-emerald-400">{$t('daemonHealth.running')}</span>
                            <div class="text-lg font-bold text-emerald-400">{summary.running}</div>
                        </div>
                        <div class="p-3 bg-slate-800/50 border border-slate-700/50 rounded-xl">
                            <span class="text-xs text-rose-400">{$t('daemonHealth.failed')}</span>
                            <div class="text-lg font-bold text-rose-400">{summary.failed}</div>
                        </div>
                        <div class="p-3 bg-slate-800/50 border border-slate-700/50 rounded-xl">
                            <span class="text-xs text-amber-400">{$t('daemonHealth.stopped')}</span>
                            <div class="text-lg font-bold text-amber-400">{summary.stopped}</div>
                        </div>
                    </div>

                    <!-- Daemons Grid / Cards -->
                    {#if daemons.length === 0}
                        <div class="text-center py-12 text-slate-400 text-sm">
                            {#if !isOnline}
                                <div class="max-w-md mx-auto space-y-2">
                                    <p class="font-medium text-slate-300">{$t('daemonHealth.runnerMissing')}</p>
                                    <p class="text-xs text-slate-500">{$t('daemonHealth.runnerMissingHint', { command: 'php artisan runner:install' })}</p>
                                </div>
                            {:else}
                                {$t('daemonHealth.noDaemons')}
                            {/if}
                        </div>
                    {:else}
                        <div class="grid grid-cols-1 md:grid-cols-2 gap-3">
                            {#each daemons as d}
                                <div class="p-4 bg-slate-800/40 hover:bg-slate-800/60 border border-slate-700/60 rounded-xl transition flex flex-col justify-between">
                                    <div class="space-y-2">
                                        <div class="flex items-center justify-between">
                                            <div class="flex items-center gap-2">
                                                <span class="w-2.5 h-2.5 rounded-full {d.is_running ? 'bg-emerald-400' : (d.is_failed ? 'bg-rose-500' : 'bg-amber-400')}"></span>
                                                <span class="font-medium text-slate-200 text-sm">{d.slug}</span>
                                                <span class="text-[10px] uppercase font-mono px-1.5 py-0.5 rounded bg-slate-700 text-slate-300">{d.kind}</span>
                                            </div>
                                            <span class="text-xs font-mono font-medium {d.is_running ? 'text-emerald-400' : (d.is_failed ? 'text-rose-400' : 'text-amber-400')}">
                                                {d.status.toUpperCase()}
                                            </span>
                                        </div>

                                        <div class="text-xs text-slate-400 grid grid-cols-3 gap-2 pt-1 font-mono">
                                            <div>PID: <span class="text-slate-300">{d.pid ?? '-'}</span></div>
                                            <div>Up: <span class="text-slate-300">{d.uptime_formatted}</span></div>
                                            <div>Restarts: <span class="text-slate-300">{d.restart_count}</span></div>
                                        </div>

                                        {#if d.schedule}
                                            <div class="text-[11px] text-indigo-300 bg-indigo-950/40 px-2 py-1 rounded border border-indigo-800/40 truncate">
                                                📅 {d.schedule}
                                            </div>
                                        {/if}
                                    </div>

                                    <!-- Action Buttons -->
                                    <div class="flex items-center justify-end gap-2 pt-3 mt-3 border-t border-slate-700/40">
                                        <button
                                            type="button"
                                            class="px-2.5 py-1 text-xs text-slate-300 hover:text-white bg-slate-700/60 hover:bg-slate-700 rounded-md transition"
                                            on:click={() => handleSelectDaemonForLogs(d.slug)}
                                        >
                                            {$t('daemonHealth.viewLog')}
                                        </button>
                                        <button
                                            type="button"
                                            class="px-2.5 py-1 text-xs font-medium text-amber-300 hover:text-white bg-amber-500/10 hover:bg-amber-500/20 border border-amber-500/20 rounded-md transition flex items-center gap-1.5 disabled:opacity-50"
                                            disabled={restartPending === d.slug}
                                            on:click={() => handleRestart(d.slug)}
                                        >
                                            {#if restartPending === d.slug}
                                                <span class="w-3 h-3 border-2 border-amber-300 border-t-transparent rounded-full animate-spin"></span>
                                            {/if}
                                            {$t('daemonHealth.restart')}
                                        </button>
                                    </div>
                                </div>
                            {/each}
                        </div>
                    {/if}

                {:else if activeTab === 'logs'}
                    <!-- Log Viewer Tab -->
                    <div class="space-y-3">
                        <div class="flex items-center justify-between">
                            <div class="flex items-center gap-2">
                                <label for="daemon-select" class="text-xs text-slate-400">{$t('daemonHealth.selectUnit')}</label>
                                <select
                                    id="daemon-select"
                                    class="bg-slate-800 border border-slate-700 text-slate-200 text-xs rounded-lg px-2.5 py-1.5 focus:ring-1 focus:ring-indigo-500"
                                    value={state.selectedSlug || ''}
                                    on:change={(e) => systemHealthStore.fetchLogs(e.target.value)}
                                >
                                    {#each daemons as d}
                                        <option value={d.slug}>{d.slug} ({d.status})</option>
                                    {/each}
                                </select>
                            </div>
                            <button
                                type="button"
                                class="px-2.5 py-1 text-xs bg-slate-800 hover:bg-slate-700 text-slate-300 rounded border border-slate-700 transition"
                                on:click={() => state.selectedSlug && systemHealthStore.fetchLogs(state.selectedSlug)}
                            >
                                {$t('daemonHealth.refreshLogs')}
                            </button>
                        </div>

                        <!-- Terminal Screen -->
                        <div class="bg-black/80 border border-slate-800 rounded-xl p-4 font-mono text-xs text-emerald-400 h-96 overflow-y-auto space-y-1 select-text">
                            {#if state.logsLoading}
                                <div class="text-slate-500 italic">{$t('daemonHealth.logsLoading')}</div>
                            {:else if state.logsError}
                                <div class="whitespace-pre-wrap break-all px-1">[Error] {state.logsError.status ? $t('daemonHealth.logsFailed', { status: state.logsError.status }) : state.logsError.message}</div>
                            {:else if state.logs.length === 0}
                                <div class="text-slate-500 italic">{$t('daemonHealth.logsEmpty')}</div>
                            {:else}
                                {#each state.logs as line}
                                    <div class="whitespace-pre-wrap break-all hover:bg-white/5 px-1 rounded">{line}</div>
                                {/each}
                            {/if}
                        </div>
                    </div>

                {:else if activeTab === 'metrics'}
                    <!-- Host Metrics Tab -->
                    {#if system}
                        <div class="space-y-4">
                            <!-- Memory Card -->
                            <div class="p-4 bg-slate-800/40 border border-slate-700/60 rounded-xl space-y-2">
                                <div class="flex justify-between items-center text-sm">
                                    <span class="font-medium text-slate-200">{$t('daemonHealth.memory')}</span>
                                    <span class="text-xs text-slate-400">{$t('daemonHealth.memoryLimit', { limit: system.memory.limit })}</span>
                                </div>
                                <div class="text-2xl font-bold text-indigo-400 font-mono">
                                    {system.memory.current_formatted}
                                </div>
                                <div class="text-xs text-slate-400">
                                    {$t('daemonHealth.memoryPeak')}: <span class="text-slate-300 font-mono">{system.memory.peak_formatted}</span>
                                </div>
                            </div>

                            <!-- Disk Card -->
                            <div class="p-4 bg-slate-800/40 border border-slate-700/60 rounded-xl space-y-2">
                                <div class="flex justify-between items-center text-sm">
                                    <span class="font-medium text-slate-200">{$t('daemonHealth.disk', { percent: system.disk.used_percent })}</span>
                                    <span class="text-xs text-slate-400">{$t('daemonHealth.diskFree', { free: system.disk.free_formatted })}</span>
                                </div>
                                <div class="w-full h-2.5 bg-slate-700 rounded-full overflow-hidden">
                                    <div class="h-full bg-gradient-to-r from-indigo-500 to-emerald-400 transition-all duration-500" style="width: {system.disk.used_percent}%"></div>
                                </div>
                                <div class="text-xs text-slate-400 flex justify-between font-mono">
                                    <span>{$t('daemonHealth.diskUsed', { value: system.disk.used_formatted })}</span>
                                    <span>{$t('daemonHealth.diskTotal', { value: system.disk.total_formatted })}</span>
                                </div>
                            </div>

                            <!-- Platform & Load Card -->
                            <div class="p-4 bg-slate-800/40 border border-slate-700/60 rounded-xl grid grid-cols-2 gap-4 text-xs">
                                <div>
                                    <span class="text-slate-400 block mb-1">{$t('daemonHealth.os')}</span>
                                    <span class="text-slate-200 font-mono">{system.os_description}</span>
                                </div>
                                <div>
                                    <span class="text-slate-400 block mb-1">{$t('daemonHealth.phpVersion')}</span>
                                    <span class="text-slate-200 font-mono">{system.php_version}</span>
                                </div>
                                {#if system.load_average}
                                    <div class="col-span-2">
                                        <span class="text-slate-400 block mb-1">{$t('daemonHealth.loadAverage')}</span>
                                        <span class="text-slate-200 font-mono">{system.load_average.join(' · ')}</span>
                                    </div>
                                {/if}
                            </div>
                        </div>
                    {:else}
                        <div class="text-center py-8 text-slate-400 text-sm">{$t('daemonHealth.metricsLoading')}</div>
                    {/if}
                {/if}
            </div>

            <!-- Modal Footer -->
            <div class="flex items-center justify-between px-6 py-3 border-t border-slate-800 bg-slate-900/90 text-xs text-slate-400">
                <span class="font-mono">{$t('daemonHealth.runnerUrl')}: {state.runnerUrl || 'http://127.0.0.1:3034'}</span>
                <span>{$t('daemonHealth.autoRefresh', { seconds: 4 })}</span>
            </div>
        </div>
    </div>
{/if}
