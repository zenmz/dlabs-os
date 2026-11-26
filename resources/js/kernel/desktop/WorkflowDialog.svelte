<script>
    import { onMount } from 'svelte';
    import { t } from '@dlabsos/i18n';
    import { workflowState } from './workflowStore.js';
    import { activityState } from './activityStore.js';
    import { agentState } from '../p2p/agentStore.js';
    import { toast } from './toastStore.js';
    import WorkflowStepper from './WorkflowStepper.svelte';
    import ArtifactPreviewModal from './ArtifactPreviewModal.svelte';
    import ActivityTimelineModal from './ActivityTimelineModal.svelte';

    let activeTab = 'detail'; // 'detail' | 'list' | 'create'
    let advanceSummary = '';
    let advanceArtifact = '';
    let newTitle = '';
    let newDesc = '';
    const roles = ['architect', 'backend', 'frontend', 'qa'];
    const noAssignees = () => Object.fromEntries(roles.map((role) => [role, '']));
    let assignees = noAssignees();

    $: trustedPeers = $agentState.peerAgents.filter((p) => p.trusted);

    function openCreate() {
        activeTab = 'create';
        agentState.loadPeerAgents();
    }

    let showAttachModal = false;
    let attachName = '';
    let attachContent = '';
    let attachFiles = null;
    let isUploading = false;

    onMount(() => {
        workflowState.load();
    });

    $: activeWf = $workflowState.activeWorkflow;

    async function handleAdvance() {
        if (!activeWf || !advanceSummary.trim()) return;
        const artifacts = advanceArtifact.trim() ? [advanceArtifact.trim()] : [];
        await workflowState.advance(activeWf.uuid, {
            summary: advanceSummary.trim(),
            artifacts,
        });
        advanceSummary = '';
        advanceArtifact = '';
    }

    async function handleUploadArtifact() {
        if (!activeWf) return;
        isUploading = true;
        try {
            if (attachFiles && attachFiles.length > 0) {
                const fd = new FormData();
                fd.append('file', attachFiles[0]);
                fd.append('creator_name', 'Desktop User');
                await workflowState.attachArtifact(activeWf.uuid, fd);
            } else if (attachName.trim() && attachContent.trim()) {
                await workflowState.attachArtifact(activeWf.uuid, {
                    name: attachName.trim(),
                    content: attachContent.trim(),
                    creator_name: 'Desktop User',
                });
            }
            attachName = '';
            attachContent = '';
            attachFiles = null;
            showAttachModal = false;
        } catch (e) {
            alert($t('workflow.attach.failed', { message: e.message }));
        } finally {
            isUploading = false;
        }
    }

    function getArtifactIcon(art) {
        if (art.is_image) return '🖼️';
        if (art.is_diff) return '🔀';
        if (art.is_markdown) return '📄';
        if (art.is_json) return '⚡';
        return '📜';
    }

    async function handleCreate() {
        if (!newTitle.trim()) return;
        let created;
        try {
            created = await workflowState.create({
                title: newTitle.trim(),
                description: newDesc.trim() || null,
                assignees: Object.fromEntries(Object.entries(assignees).filter(([, id]) => id)),
            });
        } catch (e) {
            toast({ message: $t('workflow.create.failed', { message: e.message }), variant: 'warn' });
            return;
        }
        newTitle = '';
        newDesc = '';
        assignees = noAssignees();
        activeTab = 'detail';
        workflowState.openWorkflow(created.uuid);
    }
</script>

{#if $workflowState.isDialogOpen}
    <div class="wf-backdrop" on:click|self={() => workflowState.closeDialog()}>
        <div class="wf-modal">
            <div class="wf-header">
                <div class="header-title">
                    <span class="wf-icon">⚡</span>
                    <h3>{$t('workflow.title')}</h3>
                </div>
                <div class="header-actions-top">
                    <button class="btn-audit" on:click={() => activityState.openModal({ entity_type: 'workflow', entity_uuid: activeWf?.uuid })}>
                        ⏱️ {$t('workflow.auditTrail')}
                    </button>
                    <button class="btn-close" on:click={() => workflowState.closeDialog()}>✕</button>
                </div>
            </div>

            <div class="wf-tabs">
                <button class="tab-btn" class:is-active={activeTab === 'detail'} on:click={() => activeTab = 'detail'}>
                    {$t('workflow.tab.detail')} {activeWf ? `(${activeWf.title})` : ''}
                </button>
                <button class="tab-btn" class:is-active={activeTab === 'list'} on:click={() => activeTab = 'list'}>
                    {$t('workflow.tab.list')} ({$workflowState.workflows.length})
                </button>
                <button class="tab-btn" class:is-active={activeTab === 'create'} on:click={openCreate}>
                    {$t('workflow.tab.create')}
                </button>
            </div>

            <div class="wf-body">
                {#if activeTab === 'detail'}
                    {#if activeWf}
                        <div class="detail-top">
                            <div class="title-row">
                                <h4>{activeWf.title}</h4>
                                <span class="status-pill status-{activeWf.status}">{activeWf.status}</span>
                            </div>
                            {#if activeWf.description}
                                <p class="desc-text">{activeWf.description}</p>
                            {/if}
                            <div class="control-actions">
                                <button
                                    class="btn-control"
                                    on:click={() => workflowState.togglePause(activeWf.uuid, activeWf.status === 'paused')}
                                >
                                    {activeWf.status === 'paused' ? $t('workflow.resume') : $t('workflow.pause')}
                                </button>
                            </div>
                        </div>

                        <WorkflowStepper workflow={activeWf} />

                        <div class="artifacts-box">
                            <div class="artifacts-head">
                                <h5>📦 {$t('workflow.artifacts.title', { count: $workflowState.artifacts.length })}</h5>
                                <button class="btn-toggle-attach" on:click={() => showAttachModal = !showAttachModal}>
                                    {showAttachModal ? $t('dialog.cancel') : $t('workflow.attach.toggle')}
                                </button>
                            </div>

                            {#if showAttachModal}
                                <div class="attach-form">
                                    <div class="attach-mode-field">
                                        <label>{$t('workflow.attach.upload')}</label>
                                        <input type="file" bind:files={attachFiles} class="wf-file-input" />
                                    </div>
                                    <div class="attach-or-divider">{$t('workflow.attach.or')}</div>
                                    <input
                                        type="text"
                                        placeholder={$t('workflow.attach.namePlaceholder')}
                                        bind:value={attachName}
                                        class="wf-input"
                                    />
                                    <textarea
                                        rows="3"
                                        placeholder={$t('workflow.attach.contentPlaceholder')}
                                        bind:value={attachContent}
                                        class="wf-textarea"
                                    ></textarea>
                                    <button class="btn-primary" on:click={handleUploadArtifact} disabled={isUploading}>
                                        {isUploading ? $t('workflow.attach.saving') : $t('workflow.attach.save')}
                                    </button>
                                </div>
                            {/if}

                            {#if $workflowState.artifacts.length > 0}
                                <div class="artifacts-grid">
                                    {#each $workflowState.artifacts as art}
                                        <div class="artifact-card">
                                            <div class="art-left">
                                                <span class="art-icon">{getArtifactIcon(art)}</span>
                                                <div class="art-info">
                                                    <span class="art-name" title={art.name}>{art.name}</span>
                                                    <div class="art-sub">
                                                        <span>{art.formatted_size}</span>
                                                        <span>•</span>
                                                        <span>{art.creator_name}</span>
                                                    </div>
                                                </div>
                                            </div>
                                            <div class="art-actions">
                                                <button class="btn-art-action" on:click={() => workflowState.openPreview(art)}>
                                                    👁️ {$t('workflow.artifacts.preview')}
                                                </button>
                                                <a
                                                    href="/api/workspace/artifacts/{art.uuid}/download"
                                                    class="btn-art-action btn-art-dl"
                                                    download={art.name}
                                                >
                                                    ⬇️ {$t('workflow.artifacts.download')}
                                                </a>
                                            </div>
                                        </div>
                                    {/each}
                                </div>
                            {:else}
                                <div class="empty-artifacts">{$t('workflow.artifacts.empty')}</div>
                            {/if}
                        </div>

                        {#if activeWf.status === 'active'}
                            <div class="advance-box">
                                <h5>{$t('workflow.advance.title')}</h5>
                                <div class="advance-form">
                                    <input
                                        type="text"
                                        placeholder={$t('workflow.advance.summaryPlaceholder')}
                                        bind:value={advanceSummary}
                                        class="wf-input"
                                    />
                                    <input
                                        type="text"
                                        placeholder={$t('workflow.advance.artifactPlaceholder')}
                                        bind:value={advanceArtifact}
                                        class="wf-input"
                                    />
                                    <button class="btn-advance" on:click={handleAdvance}>
                                        {$t('workflow.advance.submit')} ➜
                                    </button>
                                </div>
                            </div>
                        {/if}
                    {:else}
                        <div class="empty-state">
                            <p>{$t('workflow.noneSelected')}</p>
                            <button class="btn-primary" on:click={() => activeTab = 'list'}>{$t('workflow.pickFromList')}</button>
                        </div>
                    {/if}

                {:else if activeTab === 'list'}
                    <div class="wf-list">
                        {#each $workflowState.workflows as wf}
                            <div class="wf-card" on:click={() => { workflowState.openWorkflow(wf.uuid); activeTab = 'detail'; }}>
                                <div class="card-head">
                                    <strong>{wf.title}</strong>
                                    <span class="status-pill status-{wf.status}">{wf.status}</span>
                                </div>
                                <div class="card-sub">
                                    <span>{$t('workflow.card.step', { current: wf.current_step_index + 1, total: wf.total_steps })}</span>
                                    <span>{$t('workflow.card.role', { role: wf.current_step_role || '-' })}</span>
                                </div>
                            </div>
                        {:else}
                            <div class="empty-state">{$t('workflow.empty')}</div>
                        {/each}
                    </div>

                {:else if activeTab === 'create'}
                    <div class="create-form">
                        <h4>{$t('workflow.create.title')}</h4>
                        <p class="form-desc">{$t('workflow.create.desc')}</p>
                        <div class="form-group">
                            <label>{$t('workflow.create.titleLabel')}</label>
                            <input type="text" placeholder={$t('workflow.create.titlePlaceholder')} bind:value={newTitle} class="wf-input" />
                        </div>
                        <div class="form-group">
                            <label>{$t('workflow.create.descLabel')}</label>
                            <textarea rows="3" placeholder={$t('workflow.create.descPlaceholder')} bind:value={newDesc} class="wf-textarea"></textarea>
                        </div>
                        <div class="form-group">
                            <span class="assignee-heading">{$t('workflow.create.assigneesLabel')}</span>
                            <p class="form-desc">{$t('workflow.create.assigneesHint')}</p>
                            {#each roles as role}
                                <div class="assignee-row">
                                    <label for="wf-assignee-{role}">{$t(`workflow.role.${role}`)}</label>
                                    <select id="wf-assignee-{role}" class="wf-input" bind:value={assignees[role]}>
                                        <option value="">{$t('workflow.create.assigneeLocal')}</option>
                                        {#each trustedPeers as peer (peer.endpoint_id)}
                                            <option value={peer.endpoint_id}>{peer.peer_name}</option>
                                        {/each}
                                    </select>
                                </div>
                            {/each}
                        </div>
                        <button class="btn-create" on:click={handleCreate}>{$t('workflow.create.submit')}</button>
                    </div>
                {/if}
            </div>
        </div>
    </div>
{/if}

{#if $workflowState.activePreview}
    <ArtifactPreviewModal preview={$workflowState.activePreview} />
{/if}

<ActivityTimelineModal />

<style>
    .wf-backdrop {
        position: fixed;
        inset: 0;
        background: rgba(0, 0, 0, 0.65);
        backdrop-filter: blur(4px);
        display: flex;
        align-items: center;
        justify-content: center;
        z-index: 9999;
    }

    .wf-modal {
        background: #0f172a;
        border: 1px solid rgba(255, 255, 255, 0.15);
        border-radius: 12px;
        width: 90%;
        max-width: 680px;
        max-height: 85vh;
        display: flex;
        flex-direction: column;
        box-shadow: 0 20px 25px -5px rgba(0, 0, 0, 0.5);
        color: #f8fafc;
    }

    .wf-header {
        padding: 1rem 1.25rem;
        display: flex;
        align-items: center;
        justify-content: space-between;
        border-bottom: 1px solid rgba(255, 255, 255, 0.1);
    }

    .header-title {
        display: flex;
        align-items: center;
        gap: 0.5rem;
    }

    .header-title h3 {
        margin: 0;
        font-size: 0.9375rem;
        font-weight: 600;
    }

    .header-actions-top {
        display: flex;
        align-items: center;
        gap: 0.625rem;
    }

    .btn-audit {
        background: rgba(255, 255, 255, 0.08);
        border: 1px solid rgba(255, 255, 255, 0.15);
        color: #94a3b8;
        padding: 0.25rem 0.5rem;
        border-radius: 6px;
        font-size: 0.75rem;
        cursor: pointer;
        transition: all 0.15s ease;
    }

    .btn-audit:hover {
        background: rgba(56, 189, 248, 0.15);
        border-color: rgba(56, 189, 248, 0.4);
        color: #38bdf8;
    }

    .btn-close {
        background: none;
        border: none;
        color: rgba(255, 255, 255, 0.5);
        cursor: pointer;
        font-size: 1rem;
    }

    .wf-tabs {
        display: flex;
        border-bottom: 1px solid rgba(255, 255, 255, 0.08);
        padding: 0 1rem;
        gap: 0.5rem;
        background: rgba(0, 0, 0, 0.2);
    }

    .tab-btn {
        background: none;
        border: none;
        padding: 0.75rem 0.875rem;
        color: rgba(255, 255, 255, 0.55);
        font-size: 0.8125rem;
        cursor: pointer;
        border-bottom: 2px solid transparent;
    }

    .tab-btn.is-active {
        color: #38bdf8;
        border-color: #38bdf8;
        font-weight: 600;
    }

    .wf-body {
        padding: 1.25rem;
        overflow-y: auto;
        display: flex;
        flex-direction: column;
        gap: 1rem;
    }

    .detail-top {
        display: flex;
        flex-direction: column;
        gap: 0.375rem;
    }

    .title-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
    }

    .title-row h4 {
        margin: 0;
        font-size: 1.0625rem;
    }

    .desc-text {
        color: rgba(255, 255, 255, 0.65);
        font-size: 0.8125rem;
        margin: 0;
    }

    .status-pill {
        font-size: 0.6875rem;
        padding: 0.125rem 0.5rem;
        border-radius: 9999px;
        text-transform: uppercase;
        font-weight: 700;
        letter-spacing: 0.05em;
    }

    .status-active { background: rgba(56, 189, 248, 0.2); color: #38bdf8; }
    .status-completed { background: rgba(52, 211, 153, 0.2); color: #34d399; }
    .status-paused { background: rgba(251, 191, 36, 0.2); color: #fbbf24; }
    .status-failed { background: rgba(248, 113, 113, 0.2); color: #f87171; }

    .btn-control {
        align-self: flex-start;
        background: rgba(255, 255, 255, 0.08);
        border: 1px solid rgba(255, 255, 255, 0.15);
        color: #cbd5e1;
        padding: 0.25rem 0.625rem;
        border-radius: 4px;
        font-size: 0.75rem;
        cursor: pointer;
        margin-top: 0.25rem;
    }

    .advance-box {
        background: rgba(255, 255, 255, 0.02);
        border: 1px solid rgba(255, 255, 255, 0.08);
        border-radius: 8px;
        padding: 0.875rem;
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
    }

    .advance-box h5 {
        margin: 0;
        font-size: 0.75rem;
        color: rgba(255, 255, 255, 0.6);
        text-transform: uppercase;
    }

    .advance-form {
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
    }

    .wf-input, .wf-textarea {
        background: rgba(0, 0, 0, 0.4);
        border: 1px solid rgba(255, 255, 255, 0.15);
        border-radius: 6px;
        padding: 0.5rem 0.75rem;
        color: #f8fafc;
        font-size: 0.8125rem;
        width: 100%;
        box-sizing: border-box;
    }

    .btn-advance {
        align-self: flex-end;
        background: #0284c7;
        border: none;
        color: white;
        padding: 0.375rem 0.875rem;
        border-radius: 6px;
        font-size: 0.8125rem;
        font-weight: 600;
        cursor: pointer;
    }

    .wf-list {
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
    }

    .wf-card {
        background: rgba(255, 255, 255, 0.04);
        border: 1px solid rgba(255, 255, 255, 0.08);
        border-radius: 8px;
        padding: 0.75rem 1rem;
        cursor: pointer;
        display: flex;
        flex-direction: column;
        gap: 0.375rem;
        transition: background 0.15s ease;
    }

    .wf-card:hover {
        background: rgba(255, 255, 255, 0.08);
        border-color: rgba(56, 189, 248, 0.4);
    }

    .card-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
    }

    .card-sub {
        font-size: 0.75rem;
        color: rgba(255, 255, 255, 0.5);
        display: flex;
        gap: 1rem;
    }

    .create-form {
        display: flex;
        flex-direction: column;
        gap: 1rem;
    }

    .form-desc {
        font-size: 0.8125rem;
        color: rgba(255, 255, 255, 0.6);
        margin: 0;
    }

    .form-group {
        display: flex;
        flex-direction: column;
        gap: 0.375rem;
    }

    .assignee-heading {
        font-size: 0.75rem;
        color: #94a3b8;
    }

    .assignee-row {
        display: grid;
        grid-template-columns: 9rem 1fr;
        align-items: center;
        gap: 0.5rem;
    }

    .form-group label {
        font-size: 0.75rem;
        color: rgba(255, 255, 255, 0.8);
        font-weight: 600;
    }

    .btn-create, .btn-primary {
        background: #0284c7;
        border: none;
        color: white;
        padding: 0.5rem 1rem;
        border-radius: 6px;
        font-size: 0.8125rem;
        font-weight: 600;
        cursor: pointer;
        align-self: flex-start;
    }

    .empty-state {
        text-align: center;
        color: rgba(255, 255, 255, 0.4);
        padding: 2rem 0;
        font-size: 0.875rem;
    }

    .artifacts-box {
        background: rgba(255, 255, 255, 0.02);
        border: 1px solid rgba(255, 255, 255, 0.08);
        border-radius: 8px;
        padding: 0.875rem;
        display: flex;
        flex-direction: column;
        gap: 0.75rem;
    }

    .artifacts-head {
        display: flex;
        justify-content: space-between;
        align-items: center;
    }

    .artifacts-head h5 {
        margin: 0;
        font-size: 0.75rem;
        color: rgba(255, 255, 255, 0.6);
        text-transform: uppercase;
        letter-spacing: 0.05em;
    }

    .btn-toggle-attach {
        background: rgba(56, 189, 248, 0.12);
        border: 1px solid rgba(56, 189, 248, 0.3);
        color: #38bdf8;
        padding: 0.25rem 0.5rem;
        border-radius: 4px;
        font-size: 0.75rem;
        font-weight: 600;
        cursor: pointer;
    }

    .attach-form {
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
        background: rgba(0, 0, 0, 0.3);
        padding: 0.75rem;
        border-radius: 6px;
        border: 1px solid rgba(255, 255, 255, 0.06);
    }

    .attach-mode-field label {
        display: block;
        font-size: 0.75rem;
        color: rgba(255, 255, 255, 0.6);
        margin-bottom: 0.25rem;
    }

    .wf-file-input {
        font-size: 0.75rem;
        color: #94a3b8;
    }

    .attach-or-divider {
        text-align: center;
        font-size: 0.6875rem;
        color: rgba(255, 255, 255, 0.3);
        margin: 0.25rem 0;
    }

    .artifacts-grid {
        display: flex;
        flex-direction: column;
        gap: 0.375rem;
    }

    .artifact-card {
        display: flex;
        align-items: center;
        justify-content: space-between;
        background: rgba(255, 255, 255, 0.03);
        border: 1px solid rgba(255, 255, 255, 0.06);
        border-radius: 6px;
        padding: 0.5rem 0.75rem;
        gap: 0.5rem;
    }

    .art-left {
        display: flex;
        align-items: center;
        gap: 0.625rem;
        overflow: hidden;
    }

    .art-icon {
        font-size: 1.125rem;
        flex-shrink: 0;
    }

    .art-info {
        display: flex;
        flex-direction: column;
        overflow: hidden;
    }

    .art-name {
        font-size: 0.8125rem;
        font-weight: 500;
        color: #e2e8f0;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
    }

    .art-sub {
        display: flex;
        gap: 0.375rem;
        font-size: 0.6875rem;
        color: #94a3b8;
    }

    .art-actions {
        display: flex;
        gap: 0.375rem;
        flex-shrink: 0;
    }

    .btn-art-action {
        background: rgba(255, 255, 255, 0.08);
        border: 1px solid rgba(255, 255, 255, 0.15);
        color: #cbd5e1;
        padding: 0.25rem 0.5rem;
        border-radius: 4px;
        font-size: 0.6875rem;
        cursor: pointer;
        text-decoration: none;
    }

    .btn-art-action:hover {
        background: rgba(255, 255, 255, 0.15);
    }

    .btn-art-dl {
        color: #38bdf8;
        border-color: rgba(56, 189, 248, 0.3);
    }

    .empty-artifacts {
        font-size: 0.75rem;
        color: rgba(255, 255, 255, 0.4);
        padding: 0.5rem 0;
        font-style: italic;
    }
</style>
