<script>
    import { onMount, tick } from 'svelte';
    import { Modal, Button, Badge, Kanban, Calendar } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';
    import { taskState, filteredTasks } from './taskStore.js';
    import { agentState } from '../p2p/agentStore.js';
    import { workflowState } from './workflowStore.js';
    import { activityState } from './activityStore.js';
    import WorkflowDialog from './WorkflowDialog.svelte';
    import { toast } from './toastStore.js';

    export let onClose = () => {};
    // From an `open_intent` with slug `core.tasks`; `focusAt` changes on every request so the same task can be shown again.
    export let focusTaskId = null;
    export let focusAt = 0;

    let focusedId = null;
    let handledAt = 0;
    let loaded = false;
    let listEl;

    $: if (loaded && focusAt !== handledAt && focusTaskId !== null) showTask(focusAt, focusTaskId);

    const hasTask = (id) => ($taskState.tasks || []).some((task) => task.id === id);

    async function showTask(at, id) {
        handledAt = at;
        if (!hasTask(id)) {
            await taskState.load();
        }
        if (!hasTask(id)) {
            toast({ message: $t('tasks.focusMissing'), variant: 'warning' });
            return;
        }
        taskState.setView('list');
        taskState.setFilter('all');
        taskState.setSearch('');
        focusedId = id;
        await tick();
        listEl?.querySelector(`[data-task-id="${id}"]`)?.scrollIntoView({ block: 'center' });
    }

    let newTitle = '';
    let newPriority = 'medium';
    let newDueDate = '';

    let delegatingTask = null;
    let selectedPeer = '';
    let instructions = '';
    let delegating = false;

    function openDelegate(task) {
        delegatingTask = task;
        selectedPeer = '';
        instructions = '';
        agentState.loadPeerAgents();
    }

    function closeDelegate() {
        delegatingTask = null;
        delegating = false;
    }

    async function submitDelegate() {
        if (!delegatingTask || !selectedPeer || delegating) return;
        delegating = true;
        try {
            await taskState.delegate(delegatingTask.id, selectedPeer, instructions);
            closeDelegate();
        } catch {
            delegating = false;
        }
    }

    onMount(() => {
        taskState.load().finally(() => (loaded = true));
    });

    async function handleAdd() {
        if (!newTitle.trim()) return;
        try {
            await taskState.create({
                title: newTitle.trim(),
                priority: newPriority,
                due_date: newDueDate || null,
            });
            newTitle = '';
            newDueDate = '';
        } catch {
            // Error dipegang oleh store
        }
    }

    function handleKeyDown(e) {
        if (e.key === 'Enter') {
            handleAdd();
        }
    }

    $: kanbanColumns = [
        {
            id: 'todo',
            title: $t('tasks.status.todo'),
            items: ($taskState.tasks || []).filter((t) => t.status === 'todo'),
        },
        {
            id: 'in_progress',
            title: $t('tasks.status.inProgress'),
            items: ($taskState.tasks || []).filter((t) => t.status === 'in_progress'),
        },
        {
            id: 'done',
            title: $t('tasks.status.done'),
            items: ($taskState.tasks || []).filter((t) => t.status === 'done'),
        },
    ];

    function onKanbanChange(e) {
        const cols = e.detail;
        for (const col of cols) {
            for (const item of col.items) {
                if (item.status !== col.id) {
                    taskState.updateStatus(item.id, col.id);
                }
            }
        }
    }

    $: calendarEvents = ($taskState.tasks || [])
        .filter((t) => t.due_date)
        .map((t) => ({
            date: typeof t.due_date === 'string' ? t.due_date.slice(0, 10) : '',
            label: t.title,
            variant: t.status === 'done' ? 'success' : (t.priority === 'urgent' || t.priority === 'high' ? 'danger' : 'neutral'),
        }));

    function priorityVariant(p) {
        if (p === 'urgent') return 'danger';
        if (p === 'high') return 'warning';
        if (p === 'low') return 'neutral';
        return 'primary';
    }
</script>

<Modal bare shadow={false} draggable={false} label={$t('tasks.modalLabel')} on:backdrop={onClose}>
    <div class="tasks-panel">
        <header class="tasks-header">
            <div class="tasks-header-left">
                <h2>{$t('tasks.title')}</h2>
                <div class="tasks-stats">
                    <span class="stat-pill">{$t('tasks.stat.total', { count: $taskState.summary.total })}</span>
                    <span class="stat-pill stat-todo">{$t('tasks.stat.todo', { count: $taskState.summary.todo })}</span>
                    <span class="stat-pill stat-done">{$t('tasks.stat.done', { count: $taskState.summary.done })}</span>
                    <span class="stat-pill stat-p2p" title={$t('tasks.stat.syncTitle')}>
                        🌐 {$t('tasks.stat.sync', { topic: $taskState.activeBoardTopic })}
                    </span>
                </div>
            </div>

            <div class="tasks-header-right">
                <div class="view-switcher">
                    <button
                        type="button"
                        class="view-btn"
                        class:is-active={$taskState.activeView === 'list'}
                        on:click={() => taskState.setView('list')}
                    >
                        {$t('tasks.view.list')}
                    </button>
                    <button
                        type="button"
                        class="view-btn"
                        class:is-active={$taskState.activeView === 'kanban'}
                        on:click={() => taskState.setView('kanban')}
                    >
                        {$t('tasks.view.kanban')}
                    </button>
                    <button
                        type="button"
                        class="view-btn"
                        class:is-active={$taskState.activeView === 'calendar'}
                        on:click={() => taskState.setView('calendar')}
                    >
                        {$t('tasks.view.calendar')}
                    </button>
                </div>
                <button
                    type="button"
                    class="btn-workflow-trigger"
                    title={$t('tasks.workflowOpen')}
                    on:click={() => workflowState.openWorkflow(null)}
                >
                    ⚡ {$t('tasks.workflowButton')}
                </button>
                <button
                    type="button"
                    class="btn-audit-trigger"
                    title={$t('tasks.auditOpen')}
                    on:click={() => activityState.openModal({ entity_type: 'task' })}
                >
                    ⏱️ {$t('tasks.auditButton')}
                </button>
                <Button variant="ghost" size="sm" on:click={onClose}>✕</Button>
            </div>
        </header>

        <!-- Quick Add Box -->
        <div class="tasks-quick-add">
            <input
                type="text"
                class="quick-input"
                placeholder={$t('tasks.quickAdd.placeholder')}
                bind:value={newTitle}
                on:keydown={handleKeyDown}
            />
            <select class="quick-select" bind:value={newPriority}>
                <option value="low">{$t('tasks.priority.low')}</option>
                <option value="medium">{$t('tasks.priority.medium')}</option>
                <option value="high">{$t('tasks.priority.high')}</option>
                <option value="urgent">{$t('tasks.priority.urgent')}</option>
            </select>
            <input type="date" class="quick-date" bind:value={newDueDate} />
            <Button size="sm" variant="primary" on:click={handleAdd}>{$t('tasks.quickAdd.add')}</Button>
        </div>

        {#if $taskState.error}
            <div class="tasks-error">{$taskState.error}</div>
        {/if}

        <div class="tasks-body">
            {#if $taskState.activeView === 'list'}
                <div class="tasks-filters">
                    <div class="filter-tabs">
                        <button
                            type="button"
                            class="filter-btn"
                            class:is-active={$taskState.filter === 'all'}
                            on:click={() => taskState.setFilter('all')}
                        >
                            {$t('tasks.filter.all')}
                        </button>
                        <button
                            type="button"
                            class="filter-btn"
                            class:is-active={$taskState.filter === 'todo'}
                            on:click={() => taskState.setFilter('todo')}
                        >
                            {$t('tasks.status.todo')}
                        </button>
                        <button
                            type="button"
                            class="filter-btn"
                            class:is-active={$taskState.filter === 'in_progress'}
                            on:click={() => taskState.setFilter('in_progress')}
                        >
                            {$t('tasks.status.inProgress')}
                        </button>
                        <button
                            type="button"
                            class="filter-btn"
                            class:is-active={$taskState.filter === 'done'}
                            on:click={() => taskState.setFilter('done')}
                        >
                            {$t('tasks.status.done')}
                        </button>
                    </div>
                </div>

                <div class="tasks-list" bind:this={listEl}>
                    {#if !$filteredTasks.length}
                        <div class="tasks-empty">
                            {$taskState.loading ? $t('tasks.loading') : $t('tasks.empty')}
                        </div>
                    {:else}
                        {#each $filteredTasks as task (task.id)}
                            <div class="task-row" class:is-done={task.status === 'done'} class:is-focused={task.id === focusedId} data-task-id={task.id}>
                                <input
                                    type="checkbox"
                                    class="task-check"
                                    checked={task.status === 'done'}
                                    on:change={() => taskState.toggle(task.id)}
                                />
                                <div class="task-info">
                                    <span class="task-title">{task.title}</span>
                                    {#if task.description}
                                        <p class="task-desc">{task.description}</p>
                                    {/if}
                                    <div class="task-badges">
                                        <Badge size="xs" variant={priorityVariant(task.priority)}>
                                            {$t(`tasks.priority.${task.priority}`)}
                                        </Badge>
                                        {#if task.due_date}
                                            <span class="due-badge">📅 {task.due_date.slice(0, 10)}</span>
                                        {/if}
                                        {#if task.metadata?.created_via === 'mcp_agent'}
                                            <span class="ai-badge">🤖 AI</span>
                                        {/if}
                                        {#if task.metadata?.p2p_provenance}
                                            <span class="p2p-badge p2p-provenance" title={$t('tasks.origin', { name: task.metadata.p2p_provenance.origin_agent_name })}>
                                                🌐 {task.metadata.p2p_provenance.origin_agent_name}
                                            </span>
                                        {/if}
                                        {#if task.metadata?.p2p_delegated}
                                            <span class="p2p-badge p2p-delegated" title={$t('tasks.delegatedStatus', { status: task.metadata.p2p_delegated.status })}>
                                                📤 {task.metadata.p2p_delegated.recipient_name}
                                            </span>
                                        {/if}
                                        {#if task.workflow_id || task.metadata?.p2p_provenance?.workflow || task.metadata?.p2p_delegated?.workflow}
                                            <span
                                                class="workflow-badge"
                                                title={$t('tasks.workflowLinked')}
                                                on:click|stopPropagation={() => {
                                                    const wfUuid = task.metadata?.p2p_provenance?.workflow?.workflow_uuid
                                                        || task.metadata?.p2p_delegated?.workflow?.workflow_uuid;
                                                    workflowState.openWorkflow(wfUuid);
                                                }}
                                            >
                                                ⚡ Pipeline
                                            </span>
                                        {/if}
                                    </div>
                                </div>
                                <div class="task-row-actions">
                                    <button
                                        type="button"
                                        class="task-delegate-btn"
                                        title={$t('tasks.delegateToPeer')}
                                        on:click={() => openDelegate(task)}
                                    >
                                        🌐
                                    </button>
                                    <button
                                        type="button"
                                        class="task-del-btn"
                                        aria-label={$t('tasks.delete')}
                                        on:click={() => taskState.remove(task.id)}
                                    >
                                        ✕
                                    </button>
                                </div>
                            </div>
                        {/each}
                    {/if}
                </div>
            {:else if $taskState.activeView === 'kanban'}
                <div class="kanban-wrapper">
                    <Kanban columns={kanbanColumns} on:change={onKanbanChange}>
                        <div slot="card" let:item class="kanban-item">
                            <span class="kanban-title">{item.title}</span>
                            <div class="kanban-meta">
                                <Badge size="xs" variant={priorityVariant(item.priority)}>
                                    {$t(`tasks.priority.${item.priority}`)}
                                </Badge>
                                {#if item.due_date}
                                    <span class="due-text">{item.due_date.slice(5, 10)}</span>
                                {/if}
                                {#if item.metadata?.p2p_provenance}
                                    <span class="p2p-badge-mini" title={$t('tasks.from', { name: item.metadata.p2p_provenance.origin_agent_name })}>🌐 {$t('tasks.in')}</span>
                                {/if}
                                {#if item.metadata?.p2p_delegated}
                                    <span class="p2p-badge-mini" title={$t('tasks.to', { name: item.metadata.p2p_delegated.recipient_name })}>📤 {$t('tasks.out')}</span>
                                {/if}
                                {#if item.workflow_id || item.metadata?.p2p_provenance?.workflow || item.metadata?.p2p_delegated?.workflow}
                                    <span
                                        class="workflow-badge-mini"
                                        title={$t('tasks.workflowOpenOne')}
                                        on:click|stopPropagation={() => {
                                            const wfUuid = item.metadata?.p2p_provenance?.workflow?.workflow_uuid
                                                || item.metadata?.p2p_delegated?.workflow?.workflow_uuid;
                                            workflowState.openWorkflow(wfUuid);
                                        }}
                                    >
                                        ⚡ Flow
                                    </span>
                                {/if}
                            </div>
                        </div>
                    </Kanban>
                </div>
            {:else if $taskState.activeView === 'calendar'}
                <div class="calendar-wrapper">
                    <Calendar events={calendarEvents} />
                </div>
            {/if}
        </div>

        {#if delegatingTask}
            <div class="delegate-backdrop" on:click={closeDelegate}>
                <div class="delegate-dialog" on:click|stopPropagation>
                    <div class="delegate-header">
                        <h3>{$t('tasks.delegate.title')}</h3>
                        <button type="button" class="delegate-close" on:click={closeDelegate}>✕</button>
                    </div>
                    <p class="delegate-task-title">{$t('tasks.delegate.taskLabel')} <strong>{delegatingTask.title}</strong></p>

                    <div class="delegate-field">
                        <label for="peer-select" class="delegate-label">{$t('tasks.delegate.peerLabel')}</label>
                        {#if $agentState.loading}
                            <div class="delegate-hint">{$t('tasks.delegate.loadingPeers')}</div>
                        {:else if !$agentState.peerAgents.length}
                            <div class="delegate-hint delegate-warn">{$t('tasks.delegate.noPeers')}</div>
                        {:else}
                            <select id="peer-select" bind:value={selectedPeer} class="delegate-select">
                                <option value="">{$t('tasks.delegate.peerPlaceholder')}</option>
                                {#each $agentState.peerAgents as agent}
                                    <option value={agent.endpoint_id}>
                                        {agent.peer_name} ({agent.role || $t('tasks.delegate.defaultRole')}) {agent.online ? '🟢' : '⚪'}
                                    </option>
                                {/each}
                            </select>
                        {/if}
                    </div>

                    <div class="delegate-field">
                        <label for="delegate-instr" class="delegate-label">{$t('tasks.delegate.instructionsLabel')}</label>
                        <textarea
                            id="delegate-instr"
                            bind:value={instructions}
                            placeholder={$t('tasks.delegate.instructionsPlaceholder')}
                            rows="3"
                            class="delegate-textarea"
                        ></textarea>
                    </div>

                    <div class="delegate-actions">
                        <Button variant="neutral" size="sm" on:click={closeDelegate}>{$t('dialog.cancel')}</Button>
                        <Button
                            variant="primary"
                            size="sm"
                            disabled={!selectedPeer || delegating}
                            on:click={submitDelegate}
                        >
                            {delegating ? $t('tasks.delegate.sending') : $t('tasks.delegate.send')}
                        </Button>
                    </div>
                </div>
            </div>
        {/if}
    </div>
</Modal>

<WorkflowDialog />

<style>
    .tasks-panel {
        width: min(44rem, 95vw);
        max-height: 82vh;
        display: flex;
        flex-direction: column;
        border-radius: var(--dlabsos-radius-xl, 14px);
        border: 1px solid var(--dlabsos-surface-border, rgba(0, 0, 0, 0.1));
        background: var(--dlabsos-surface, #ffffff);
        backdrop-filter: blur(8px);
        box-shadow: 0 24px 48px -12px rgba(15, 23, 42, 0.35);
        padding: 1.1rem 1.25rem;
        box-sizing: border-box;
    }
    .tasks-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        gap: 0.8rem;
        margin-bottom: 0.8rem;
        flex-wrap: wrap;
    }
    .tasks-header-left {
        display: flex;
        align-items: center;
        gap: 0.75rem;
    }
    .tasks-header h2 {
        font-size: 1.05rem;
        font-weight: 700;
        margin: 0;
        color: var(--dlabsos-text, #0f172a);
    }
    .tasks-stats {
        display: flex;
        gap: 0.3rem;
    }
    .stat-pill {
        font-size: 0.65rem;
        font-weight: 600;
        padding: 0.15rem 0.45rem;
        border-radius: 9999px;
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.05));
        color: var(--dlabsos-text-muted, #64748b);
    }
    .stat-todo {
        color: #2563eb;
    }
    .stat-done {
        color: #16a34a;
    }
    .stat-p2p {
        color: #0284c7;
        background: rgba(56, 189, 248, 0.12);
        border: 1px solid rgba(56, 189, 248, 0.25);
    }
    .tasks-header-right {
        display: flex;
        align-items: center;
        gap: 0.6rem;
    }
    .view-switcher {
        display: flex;
        gap: 0.2rem;
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.04));
        padding: 2px;
        border-radius: var(--dlabsos-radius-sm, 6px);
    }
    .view-btn {
        background: transparent;
        border: none;
        font-size: 0.7rem;
        font-weight: 500;
        padding: 0.22rem 0.6rem;
        border-radius: var(--dlabsos-radius-sm, 4px);
        color: var(--dlabsos-text-muted, #64748b);
        cursor: pointer;
        transition: all 0.15s ease;
    }
    .view-btn.is-active {
        background: var(--dlabsos-surface, #ffffff);
        color: var(--dlabsos-text, #0f172a);
        box-shadow: 0 1px 3px rgba(0, 0, 0, 0.08);
    }
    .tasks-quick-add {
        display: flex;
        gap: 0.45rem;
        padding: 0.55rem;
        background: var(--dlabsos-bg-muted, #f8fafc);
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.08));
        border-radius: var(--dlabsos-radius-md, 8px);
        margin-bottom: 0.75rem;
    }
    .quick-input {
        flex: 1;
        background: transparent;
        border: none;
        font-size: 0.78rem;
        color: var(--dlabsos-text, #0f172a);
        outline: none;
        padding: 0 0.3rem;
    }
    .quick-select,
    .quick-date {
        background: var(--dlabsos-surface, #ffffff);
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.12));
        border-radius: var(--dlabsos-radius-sm, 4px);
        font-size: 0.7rem;
        padding: 0.18rem 0.4rem;
        color: var(--dlabsos-text, #0f172a);
    }
    .tasks-error {
        color: var(--dlabsos-danger, #ef4444);
        font-size: 0.75rem;
        margin-bottom: 0.5rem;
    }
    .tasks-body {
        overflow-y: auto;
        flex: 1;
        min-height: 280px;
    }
    .tasks-filters {
        display: flex;
        justify-content: flex-start;
        margin-bottom: 0.6rem;
    }
    .filter-tabs {
        display: flex;
        gap: 0.25rem;
    }
    .filter-btn {
        background: transparent;
        border: none;
        font-size: 0.68rem;
        font-weight: 500;
        padding: 0.18rem 0.5rem;
        border-radius: 4px;
        color: var(--dlabsos-text-muted, #64748b);
        cursor: pointer;
    }
    .filter-btn.is-active {
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.08));
        color: var(--dlabsos-text, #0f172a);
        font-weight: 600;
    }
    .tasks-list {
        display: flex;
        flex-direction: column;
        gap: 0.4rem;
    }
    .tasks-empty {
        text-align: center;
        padding: 2.5rem 1rem;
        font-size: 0.78rem;
        color: var(--dlabsos-text-muted, #64748b);
    }
    .task-row {
        display: flex;
        align-items: flex-start;
        gap: 0.6rem;
        padding: 0.55rem 0.65rem;
        background: var(--dlabsos-surface, #ffffff);
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.06));
        border-radius: var(--dlabsos-radius-md, 6px);
        transition: background 0.15s ease;
    }
    .task-row.is-focused {
        border-color: var(--dlabsos-primary, #2563eb);
        box-shadow: 0 0 0 1px var(--dlabsos-primary, #2563eb);
    }
    .task-row:hover {
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.02));
    }
    .task-row.is-done .task-title {
        text-decoration: line-through;
        opacity: 0.55;
    }
    .task-check {
        margin-top: 0.15rem;
        cursor: pointer;
    }
    .task-info {
        flex: 1;
        display: flex;
        flex-direction: column;
        gap: 0.15rem;
    }
    .task-title {
        font-size: 0.78rem;
        font-weight: 500;
        color: var(--dlabsos-text, #0f172a);
    }
    .task-desc {
        font-size: 0.68rem;
        color: var(--dlabsos-text-muted, #64748b);
        margin: 0;
    }
    .task-badges {
        display: flex;
        align-items: center;
        gap: 0.35rem;
        margin-top: 0.15rem;
    }
    .due-badge,
    .ai-badge {
        font-size: 0.62rem;
        color: var(--dlabsos-text-muted, #64748b);
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.04));
        padding: 0.1rem 0.3rem;
        border-radius: 4px;
    }
    .p2p-badge {
        font-size: 0.62rem;
        font-weight: 500;
        padding: 0.1rem 0.35rem;
        border-radius: 4px;
    }
    .p2p-provenance {
        color: #0284c7;
        background: rgba(2, 132, 199, 0.1);
    }
    .p2p-delegated {
        color: #8b5cf6;
        background: rgba(139, 92, 246, 0.1);
    }
    .p2p-badge-mini {
        font-size: 0.58rem;
        font-weight: 600;
        padding: 0.05rem 0.25rem;
        border-radius: 3px;
        color: #0284c7;
        background: rgba(2, 132, 199, 0.12);
    }
    .task-row-actions {
        display: flex;
        align-items: center;
        gap: 0.2rem;
    }
    .task-delegate-btn,
    .task-del-btn {
        background: transparent;
        border: none;
        color: var(--dlabsos-text-muted, #94a3b8);
        cursor: pointer;
        font-size: 0.75rem;
        padding: 0.1rem 0.3rem;
        border-radius: 4px;
        transition: all 0.15s ease;
    }
    .task-delegate-btn:hover {
        color: #0284c7;
        background: rgba(2, 132, 199, 0.1);
    }
    .task-del-btn:hover {
        color: var(--dlabsos-danger, #ef4444);
        background: rgba(239, 68, 68, 0.08);
    }
    .delegate-backdrop {
        position: absolute;
        inset: 0;
        background: rgba(15, 23, 42, 0.45);
        backdrop-filter: blur(2px);
        display: flex;
        align-items: center;
        justify-content: center;
        border-radius: var(--dlabsos-radius-xl, 14px);
        z-index: 50;
    }
    .delegate-dialog {
        width: min(24rem, 90%);
        background: var(--dlabsos-surface, #ffffff);
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.1));
        border-radius: var(--dlabsos-radius-lg, 10px);
        box-shadow: 0 16px 32px rgba(0, 0, 0, 0.2);
        padding: 1rem 1.1rem;
        display: flex;
        flex-direction: column;
        gap: 0.75rem;
    }
    .delegate-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
    }
    .delegate-header h3 {
        margin: 0;
        font-size: 0.9rem;
        font-weight: 600;
        color: var(--dlabsos-text, #0f172a);
    }
    .delegate-close {
        background: transparent;
        border: none;
        color: var(--dlabsos-text-muted, #94a3b8);
        cursor: pointer;
        font-size: 0.85rem;
    }
    .delegate-task-title {
        font-size: 0.75rem;
        color: var(--dlabsos-text-muted, #64748b);
        margin: 0;
    }
    .delegate-field {
        display: flex;
        flex-direction: column;
        gap: 0.3rem;
    }
    .delegate-label {
        font-size: 0.7rem;
        font-weight: 500;
        color: var(--dlabsos-text, #0f172a);
    }
    .delegate-hint {
        font-size: 0.7rem;
        color: var(--dlabsos-text-muted, #64748b);
    }
    .delegate-warn {
        color: #d97706;
    }
    .delegate-select,
    .delegate-textarea {
        width: 100%;
        font-size: 0.75rem;
        border: 1px solid var(--dlabsos-border, #cbd5e1);
        border-radius: var(--dlabsos-radius-sm, 4px);
        background: var(--dlabsos-surface, #ffffff);
        color: var(--dlabsos-text, #0f172a);
        padding: 0.35rem 0.5rem;
        box-sizing: border-box;
    }
    .delegate-actions {
        display: flex;
        justify-content: flex-end;
        gap: 0.5rem;
        margin-top: 0.25rem;
    }
    .kanban-wrapper,
    .calendar-wrapper {
        padding: 0.4rem 0;
    }
    .kanban-item {
        display: flex;
        flex-direction: column;
        gap: 0.3rem;
    }
    .kanban-title {
        font-size: 0.72rem;
        font-weight: 500;
        color: var(--dlabsos-text, #0f172a);
    }
    .kanban-meta {
        display: flex;
        align-items: center;
        gap: 0.3rem;
    }
    .due-text {
        font-size: 0.6rem;
        color: var(--dlabsos-text-muted, #64748b);
    }
    .btn-workflow-trigger {
        font-size: 0.72rem;
        font-weight: 600;
        padding: 0.25rem 0.5rem;
        border-radius: var(--dlabsos-radius-sm, 4px);
        background: rgba(56, 189, 248, 0.15);
        color: #0284c7;
        border: 1px solid rgba(56, 189, 248, 0.4);
        cursor: pointer;
        display: flex;
        align-items: center;
        gap: 0.25rem;
    }
    .btn-audit-trigger {
        font-size: 0.72rem;
        font-weight: 600;
        padding: 0.25rem 0.5rem;
        border-radius: var(--dlabsos-radius-sm, 4px);
        background: rgba(255, 255, 255, 0.08);
        color: var(--dlabsos-text-muted, #94a3b8);
        border: 1px solid rgba(255, 255, 255, 0.15);
        cursor: pointer;
        display: flex;
        align-items: center;
        gap: 0.25rem;
        transition: all 0.15s ease;
    }
    .btn-audit-trigger:hover {
        background: rgba(56, 189, 248, 0.15);
        color: #38bdf8;
        border-color: rgba(56, 189, 248, 0.4);
    }
    .workflow-badge {
        font-size: 0.65rem;
        padding: 0.1rem 0.35rem;
        border-radius: 9999px;
        background: rgba(56, 189, 248, 0.12);
        color: #0284c7;
        border: 1px solid rgba(56, 189, 248, 0.35);
        font-weight: 600;
        cursor: pointer;
    }
    .workflow-badge-mini {
        font-size: 0.58rem;
        padding: 0.05rem 0.3rem;
        border-radius: 3px;
        background: rgba(56, 189, 248, 0.15);
        color: #0284c7;
        font-weight: 600;
        cursor: pointer;
    }
</style>
