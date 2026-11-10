<script>
    import { onMount } from 'svelte';
    import { Modal, Button, Badge, Kanban, Calendar } from '@dlabsos/ui';
    import { taskState, filteredTasks } from './taskStore.js';

    export let onClose = () => {};

    let newTitle = '';
    let newPriority = 'medium';
    let newDueDate = '';

    onMount(() => {
        taskState.load();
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
            title: 'To Do',
            items: ($taskState.tasks || []).filter((t) => t.status === 'todo'),
        },
        {
            id: 'in_progress',
            title: 'Sedang Dikerjakan',
            items: ($taskState.tasks || []).filter((t) => t.status === 'in_progress'),
        },
        {
            id: 'done',
            title: 'Selesai',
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

<Modal bare shadow={false} draggable={false} label="Pengelola Tugas & Agenda" on:backdrop={onClose}>
    <div class="tasks-panel">
        <header class="tasks-header">
            <div class="tasks-header-left">
                <h2>Tugas & Agenda</h2>
                <div class="tasks-stats">
                    <span class="stat-pill">Total: {$taskState.summary.total}</span>
                    <span class="stat-pill stat-todo">Todo: {$taskState.summary.todo}</span>
                    <span class="stat-pill stat-done">Selesai: {$taskState.summary.done}</span>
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
                        Daftar
                    </button>
                    <button
                        type="button"
                        class="view-btn"
                        class:is-active={$taskState.activeView === 'kanban'}
                        on:click={() => taskState.setView('kanban')}
                    >
                        Kanban
                    </button>
                    <button
                        type="button"
                        class="view-btn"
                        class:is-active={$taskState.activeView === 'calendar'}
                        on:click={() => taskState.setView('calendar')}
                    >
                        Kalender
                    </button>
                </div>
                <Button variant="ghost" size="sm" on:click={onClose}>✕</Button>
            </div>
        </header>

        <!-- Quick Add Box -->
        <div class="tasks-quick-add">
            <input
                type="text"
                class="quick-input"
                placeholder="Tambah tugas baru (tekan Enter)..."
                bind:value={newTitle}
                on:keydown={handleKeyDown}
            />
            <select class="quick-select" bind:value={newPriority}>
                <option value="low">Rendah</option>
                <option value="medium">Sedang</option>
                <option value="high">Tinggi</option>
                <option value="urgent">Mendesak</option>
            </select>
            <input type="date" class="quick-date" bind:value={newDueDate} />
            <Button size="sm" variant="primary" on:click={handleAdd}>+ Tambah</Button>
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
                            Semua
                        </button>
                        <button
                            type="button"
                            class="filter-btn"
                            class:is-active={$taskState.filter === 'todo'}
                            on:click={() => taskState.setFilter('todo')}
                        >
                            To Do
                        </button>
                        <button
                            type="button"
                            class="filter-btn"
                            class:is-active={$taskState.filter === 'in_progress'}
                            on:click={() => taskState.setFilter('in_progress')}
                        >
                            Sedang Dikerjakan
                        </button>
                        <button
                            type="button"
                            class="filter-btn"
                            class:is-active={$taskState.filter === 'done'}
                            on:click={() => taskState.setFilter('done')}
                        >
                            Selesai
                        </button>
                    </div>
                </div>

                <div class="tasks-list">
                    {#if !$filteredTasks.length}
                        <div class="tasks-empty">
                            {$taskState.loading ? 'Memuat daftar tugas...' : 'Tidak ada tugas pada filter ini.'}
                        </div>
                    {:else}
                        {#each $filteredTasks as task (task.id)}
                            <div class="task-row" class:is-done={task.status === 'done'}>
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
                                            {task.priority}
                                        </Badge>
                                        {#if task.due_date}
                                            <span class="due-badge">📅 {task.due_date.slice(0, 10)}</span>
                                        {/if}
                                        {#if task.metadata?.created_via === 'mcp_agent'}
                                            <span class="ai-badge">🤖 AI</span>
                                        {/if}
                                    </div>
                                </div>
                                <button
                                    type="button"
                                    class="task-del-btn"
                                    aria-label="Hapus tugas"
                                    on:click={() => taskState.remove(task.id)}
                                >
                                    ✕
                                </button>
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
                                    {item.priority}
                                </Badge>
                                {#if item.due_date}
                                    <span class="due-text">{item.due_date.slice(5, 10)}</span>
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
    </div>
</Modal>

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
    .task-del-btn {
        background: transparent;
        border: none;
        color: var(--dlabsos-text-muted, #94a3b8);
        cursor: pointer;
        font-size: 0.75rem;
        padding: 0.1rem 0.3rem;
        border-radius: 4px;
    }
    .task-del-btn:hover {
        color: var(--dlabsos-danger, #ef4444);
        background: rgba(239, 68, 68, 0.08);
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
</style>
