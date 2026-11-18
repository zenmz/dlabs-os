<script>
    import { onMount } from 'svelte';
    import { t } from '@dlabsos/i18n';
    import { activityState } from './activityStore.js';
    import { Timeline } from '../components/ui/index.js';

    let expandedUuids = {};

    function toggleExpand(uuid) {
        expandedUuids[uuid] = !expandedUuids[uuid];
    }

    $: timelineItems = ($activityState.activities || []).map((a) => ({
        id: a.uuid,
        title: a.summary,
        time: a.time_ago || a.created_at,
        variant: a.timeline_variant || 'default',
        raw: a,
    }));

    function handleFilterEntity(type) {
        activityState.setFilter('entity_type', type);
    }

    function handleFilterActor(actor) {
        activityState.setFilter('actor_type', actor);
    }

    function handleFilterSeverity(sev) {
        activityState.setFilter('severity', sev);
    }
</script>

{#if $activityState.isModalOpen}
    <div class="act-backdrop" on:click|self={() => activityState.closeModal()}>
        <div class="act-modal">
            <div class="act-header">
                <div class="header-left">
                    <span class="header-icon">⏱️</span>
                    <div>
                        <h3>{$t('activity.title')}</h3>
                        <p class="header-desc">
                            {$t('activity.summary', { count: Number($activityState.summary.total), agent: $activityState.summary.by_actor.agent, user: $activityState.summary.by_actor.user })}
                        </p>
                    </div>
                </div>
                <button class="btn-close" on:click={() => activityState.closeModal()}>✕</button>
            </div>

            <!-- Filter Bar -->
            <div class="act-filter-bar">
                <div class="filter-group">
                    <span class="filter-label">{$t('activity.filter.entity')}</span>
                    <button class="pill-btn" class:is-active={!$activityState.filter.entity_type} on:click={() => handleFilterEntity('')}>{$t('activity.filter.all')}</button>
                    <button class="pill-btn" class:is-active={$activityState.filter.entity_type === 'workflow'} on:click={() => handleFilterEntity('workflow')}>⚡ {$t('activity.entity.workflow')}</button>
                    <button class="pill-btn" class:is-active={$activityState.filter.entity_type === 'task'} on:click={() => handleFilterEntity('task')}>📋 {$t('activity.entity.task')}</button>
                    <button class="pill-btn" class:is-active={$activityState.filter.entity_type === 'artifact'} on:click={() => handleFilterEntity('artifact')}>📦 {$t('activity.entity.artifact')}</button>
                    <button class="pill-btn" class:is-active={$activityState.filter.entity_type === 'p2p'} on:click={() => handleFilterEntity('p2p')}>🌐 P2P</button>
                </div>

                <div class="filter-group">
                    <span class="filter-label">{$t('activity.filter.actor')}</span>
                    <button class="pill-btn" class:is-active={!$activityState.filter.actor_type} on:click={() => handleFilterActor('')}>{$t('activity.filter.all')}</button>
                    <button class="pill-btn" class:is-active={$activityState.filter.actor_type === 'agent'} on:click={() => handleFilterActor('agent')}>🤖 {$t('activity.actor.agent')}</button>
                    <button class="pill-btn" class:is-active={$activityState.filter.actor_type === 'user'} on:click={() => handleFilterActor('user')}>👤 {$t('activity.actor.user')}</button>
                </div>
            </div>

            <div class="act-body">
                {#if $activityState.loading}
                    <div class="act-loading">{$t('activity.loading')}</div>
                {:else if timelineItems.length > 0}
                    <Timeline items={timelineItems} let:item>
                        <div class="act-item-card">
                            <div class="act-item-head">
                                <div class="item-title-row">
                                    <span class="entity-icon">{item.raw.icon}</span>
                                    <span class="actor-badge actor-{item.raw.actor_type}">{item.raw.actor_name}</span>
                                    <span class="item-summary">{item.title}</span>
                                </div>
                                <span class="item-time">{item.time}</span>
                            </div>

                            {#if item.raw.details && Object.keys(item.raw.details).length > 0}
                                <div class="details-section">
                                    <button class="btn-toggle-details" on:click={() => toggleExpand(item.id)}>
                                        {expandedUuids[item.id] ? $t('activity.details.hide') : $t('activity.details.show')}
                                    </button>
                                    {#if expandedUuids[item.id]}
                                        <pre class="details-pre">{JSON.stringify(item.raw.details, null, 2)}</pre>
                                    {/if}
                                </div>
                            {/if}
                        </div>
                    </Timeline>
                {:else}
                    <div class="empty-state">
                        <p>{$t('activity.empty')}</p>
                    </div>
                {/if}
            </div>

            <div class="act-footer">
                <button class="btn-refresh" on:click={() => activityState.load()}>🔄 {$t('activity.refresh')}</button>
                <button class="btn-secondary" on:click={() => activityState.closeModal()}>{$t('dialog.close')}</button>
            </div>
        </div>
    </div>
{/if}

<style>
    .act-backdrop {
        position: fixed;
        inset: 0;
        background: rgba(0, 0, 0, 0.7);
        backdrop-filter: blur(5px);
        display: flex;
        align-items: center;
        justify-content: center;
        z-index: 10002;
    }

    .act-modal {
        background: #090d16;
        border: 1px solid rgba(255, 255, 255, 0.16);
        border-radius: 12px;
        width: 90%;
        max-width: 720px;
        max-height: 85vh;
        display: flex;
        flex-direction: column;
        box-shadow: 0 25px 35px -5px rgba(0, 0, 0, 0.6);
        color: #f1f5f9;
        overflow: hidden;
    }

    .act-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 1rem 1.25rem;
        background: rgba(255, 255, 255, 0.03);
        border-bottom: 1px solid rgba(255, 255, 255, 0.08);
    }

    .header-left {
        display: flex;
        align-items: center;
        gap: 0.75rem;
    }

    .header-icon {
        font-size: 1.5rem;
    }

    .header-left h3 {
        margin: 0;
        font-size: 1.0625rem;
        font-weight: 600;
    }

    .header-desc {
        margin: 0.125rem 0 0 0;
        font-size: 0.75rem;
        color: #94a3b8;
    }

    .btn-close {
        background: none;
        border: none;
        color: rgba(255, 255, 255, 0.5);
        cursor: pointer;
        font-size: 1.125rem;
    }

    .act-filter-bar {
        display: flex;
        flex-wrap: wrap;
        gap: 1rem;
        padding: 0.625rem 1.25rem;
        background: rgba(0, 0, 0, 0.25);
        border-bottom: 1px solid rgba(255, 255, 255, 0.06);
    }

    .filter-group {
        display: flex;
        align-items: center;
        gap: 0.375rem;
    }

    .filter-label {
        font-size: 0.6875rem;
        color: #64748b;
        font-weight: 600;
        text-transform: uppercase;
        margin-right: 0.125rem;
    }

    .pill-btn {
        background: rgba(255, 255, 255, 0.06);
        border: 1px solid rgba(255, 255, 255, 0.1);
        color: #94a3b8;
        padding: 0.1875rem 0.5rem;
        border-radius: 9999px;
        font-size: 0.6875rem;
        cursor: pointer;
        transition: all 0.15s ease;
    }

    .pill-btn:hover {
        background: rgba(255, 255, 255, 0.12);
        color: #f1f5f9;
    }

    .pill-btn.is-active {
        background: rgba(56, 189, 248, 0.2);
        border-color: rgba(56, 189, 248, 0.5);
        color: #38bdf8;
        font-weight: 600;
    }

    .act-body {
        padding: 1.25rem;
        overflow-y: auto;
        flex: 1;
    }

    .act-item-card {
        display: flex;
        flex-direction: column;
        gap: 0.375rem;
        background: rgba(255, 255, 255, 0.02);
        border: 1px solid rgba(255, 255, 255, 0.06);
        border-radius: 8px;
        padding: 0.625rem 0.875rem;
        margin-bottom: 0.5rem;
    }

    .act-item-head {
        display: flex;
        justify-content: space-between;
        align-items: flex-start;
        gap: 0.75rem;
    }

    .item-title-row {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: 0.5rem;
    }

    .entity-icon {
        font-size: 1rem;
    }

    .actor-badge {
        font-size: 0.6875rem;
        padding: 0.125rem 0.375rem;
        border-radius: 4px;
        font-weight: 600;
    }

    .actor-agent {
        background: rgba(56, 189, 248, 0.15);
        color: #38bdf8;
    }

    .actor-user {
        background: rgba(52, 211, 153, 0.15);
        color: #34d399;
    }

    .actor-system {
        background: rgba(251, 191, 36, 0.15);
        color: #fbbf24;
    }

    .item-summary {
        font-size: 0.8125rem;
        color: #e2e8f0;
    }

    .item-time {
        font-size: 0.6875rem;
        color: #64748b;
        white-space: nowrap;
    }

    .details-section {
        margin-top: 0.25rem;
    }

    .btn-toggle-details {
        background: none;
        border: none;
        color: #38bdf8;
        font-size: 0.6875rem;
        cursor: pointer;
        padding: 0;
    }

    .details-pre {
        margin: 0.375rem 0 0 0;
        background: #02040a;
        border: 1px solid rgba(255, 255, 255, 0.08);
        border-radius: 4px;
        padding: 0.5rem;
        font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
        font-size: 0.6875rem;
        color: #cbd5e1;
        overflow-x: auto;
    }

    .act-footer {
        display: flex;
        justify-content: space-between;
        align-items: center;
        padding: 0.75rem 1.25rem;
        background: rgba(255, 255, 255, 0.02);
        border-top: 1px solid rgba(255, 255, 255, 0.08);
    }

    .btn-refresh {
        background: none;
        border: 1px solid rgba(255, 255, 255, 0.12);
        color: #94a3b8;
        padding: 0.3125rem 0.625rem;
        border-radius: 6px;
        font-size: 0.75rem;
        cursor: pointer;
    }

    .btn-secondary {
        background: rgba(255, 255, 255, 0.08);
        border: 1px solid rgba(255, 255, 255, 0.15);
        color: #cbd5e1;
        padding: 0.3125rem 0.75rem;
        border-radius: 6px;
        font-size: 0.75rem;
        cursor: pointer;
    }

    .act-loading, .empty-state {
        text-align: center;
        color: rgba(255, 255, 255, 0.4);
        padding: 2.5rem 0;
        font-size: 0.8125rem;
    }
</style>
