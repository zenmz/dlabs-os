<script>
    import { t } from '@dlabsos/i18n';

    export let workflow = null;

    function roleLabel(role, tr) {
        switch (role) {
            case 'architect': return tr('workflow.role.architect');
            case 'backend': return tr('workflow.role.backend');
            case 'frontend': return tr('workflow.role.frontend');
            case 'qa': return tr('workflow.role.qa');
            default: return role || tr('workflow.role.default');
        }
    }

    function roleBadgeColor(role) {
        switch (role) {
            case 'architect': return 'border-amber-500/40 text-amber-300 bg-amber-500/10';
            case 'backend': return 'border-emerald-500/40 text-emerald-300 bg-emerald-500/10';
            case 'frontend': return 'border-sky-500/40 text-sky-300 bg-sky-500/10';
            case 'qa': return 'border-purple-500/40 text-purple-300 bg-purple-500/10';
            default: return 'border-slate-500/40 text-slate-300 bg-slate-500/10';
        }
    }
</script>

{#if workflow && workflow.steps}
    <div class="workflow-stepper">
        <div class="stepper-track">
            {#each workflow.steps as step, idx}
                <div class="stepper-item" class:is-active={idx === workflow.current_step_index && workflow.status === 'active'} class:is-completed={step.status === 'completed'} class:is-failed={step.status === 'failed'}>
                    <div class="step-node">
                        {#if step.status === 'completed'}
                            <span class="node-icon">✓</span>
                        {:else if step.status === 'failed'}
                            <span class="node-icon">✕</span>
                        {:else if idx === workflow.current_step_index && workflow.status === 'active'}
                            <span class="node-icon animate-pulse">●</span>
                        {:else}
                            <span class="node-icon">{idx + 1}</span>
                        {/if}
                    </div>

                    <div class="step-meta">
                        <span class="role-pill {roleBadgeColor(step.role)}">
                            {roleLabel(step.role, $t)}
                        </span>
                        <span class="step-title" title={step.title}>{step.title}</span>
                        <span class="step-status">
                            {step.status === 'completed' ? $t('tasks.status.done') : (idx === workflow.current_step_index ? $t('tasks.status.inProgress') : $t('workflow.step.waiting'))}
                        </span>
                    </div>

                    {#if idx < workflow.steps.length - 1}
                        <div class="connector-line" class:line-completed={step.status === 'completed'}></div>
                    {/if}
                </div>
            {/each}
        </div>

        {#if workflow.current_step}
            <div class="active-step-card">
                <div class="card-header">
                    <span class="active-label">{$t('workflow.step.active')}</span>
                    <strong>{workflow.current_step.title}</strong>
                    <span class="role-badge {roleBadgeColor(workflow.current_step.role)}">
                        {roleLabel(workflow.current_step.role, $t)}
                    </span>
                </div>
                {#if workflow.current_step.instructions}
                    <p class="instructions-text">{workflow.current_step.instructions}</p>
                {/if}
                {#if workflow.current_step.assignee_peer_id}
                    <div class="assignee-info">
                        <span class="label">{$t('workflow.step.assignee')}</span>
                        <code>{workflow.current_step.assignee_peer_id.slice(0, 16)}...</code>
                    </div>
                {/if}
            </div>
        {/if}

        {#if workflow.context && workflow.context.step_outputs && Object.keys(workflow.context.step_outputs).length > 0}
            <div class="context-outputs">
                <h4 class="context-title">{$t('workflow.step.outputs')}</h4>
                <div class="output-list">
                    {#each Object.entries(workflow.context.step_outputs) as [stepId, output]}
                        <div class="output-item">
                            <div class="output-head">
                                <span class="role-tag {roleBadgeColor(output.role)}">{roleLabel(output.role, $t)}</span>
                                <span class="output-title">{output.title}</span>
                            </div>
                            {#if output.result && output.result.summary}
                                <p class="output-summary">{output.result.summary}</p>
                            {/if}
                            {#if output.result && output.result.artifacts && output.result.artifacts.length > 0}
                                <div class="output-artifacts">
                                    <span class="art-label">{$t('workflow.step.artifacts')}</span>
                                    {#each output.result.artifacts as art}
                                        <code class="art-badge">{art}</code>
                                    {/each}
                                </div>
                            {/if}
                        </div>
                    {/each}
                </div>
            </div>
        {/if}
    </div>
{/if}

<style>
    .workflow-stepper {
        display: flex;
        flex-direction: column;
        gap: 1.25rem;
        padding: 0.5rem 0;
    }

    .stepper-track {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        position: relative;
        gap: 0.5rem;
    }

    .stepper-item {
        flex: 1;
        display: flex;
        flex-direction: column;
        align-items: center;
        text-align: center;
        position: relative;
    }

    .step-node {
        width: 32px;
        height: 32px;
        border-radius: 50%;
        display: flex;
        align-items: center;
        justify-content: center;
        font-size: 0.8125rem;
        font-weight: 700;
        background: rgba(255, 255, 255, 0.05);
        border: 2px solid rgba(255, 255, 255, 0.2);
        color: rgba(255, 255, 255, 0.6);
        z-index: 2;
        transition: all 0.2s ease;
    }

    .is-active .step-node {
        border-color: #38bdf8;
        background: rgba(56, 189, 248, 0.2);
        color: #38bdf8;
        box-shadow: 0 0 12px rgba(56, 189, 248, 0.4);
    }

    .is-completed .step-node {
        border-color: #34d399;
        background: rgba(52, 211, 153, 0.2);
        color: #34d399;
    }

    .is-failed .step-node {
        border-color: #f87171;
        background: rgba(248, 113, 113, 0.2);
        color: #f87171;
    }

    .connector-line {
        position: absolute;
        top: 16px;
        left: 50%;
        width: 100%;
        height: 2px;
        background: rgba(255, 255, 255, 0.1);
        z-index: 1;
    }

    .connector-line.line-completed {
        background: #34d399;
    }

    .step-meta {
        margin-top: 0.5rem;
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 0.25rem;
    }

    .role-pill {
        font-size: 0.6875rem;
        padding: 0.125rem 0.375rem;
        border-radius: 9999px;
        border: 1px solid;
        font-weight: 600;
    }

    .step-title {
        font-size: 0.75rem;
        font-weight: 600;
        color: rgba(255, 255, 255, 0.85);
        max-width: 110px;
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
    }

    .step-status {
        font-size: 0.6875rem;
        color: rgba(255, 255, 255, 0.45);
    }

    .active-step-card {
        background: rgba(56, 189, 248, 0.05);
        border: 1px solid rgba(56, 189, 248, 0.25);
        border-radius: 8px;
        padding: 0.875rem 1rem;
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
    }

    .card-header {
        display: flex;
        align-items: center;
        gap: 0.5rem;
        font-size: 0.8125rem;
        color: #f8fafc;
    }

    .active-label {
        font-size: 0.75rem;
        color: #38bdf8;
        font-weight: 600;
        text-transform: uppercase;
        letter-spacing: 0.05em;
    }

    .role-badge {
        font-size: 0.6875rem;
        padding: 0.125rem 0.5rem;
        border-radius: 4px;
        border: 1px solid;
    }

    .instructions-text {
        font-size: 0.8125rem;
        color: rgba(255, 255, 255, 0.75);
        line-height: 1.4;
        margin: 0;
    }

    .assignee-info {
        font-size: 0.75rem;
        color: rgba(255, 255, 255, 0.5);
    }

    .assignee-info code {
        background: rgba(0, 0, 0, 0.3);
        padding: 0.125rem 0.375rem;
        border-radius: 4px;
        color: #38bdf8;
    }

    .context-outputs {
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
        margin-top: 0.25rem;
    }

    .context-title {
        font-size: 0.75rem;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.05em;
        color: rgba(255, 255, 255, 0.5);
        margin: 0;
    }

    .output-list {
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
    }

    .output-item {
        background: rgba(255, 255, 255, 0.03);
        border: 1px solid rgba(255, 255, 255, 0.08);
        border-radius: 6px;
        padding: 0.625rem 0.75rem;
        font-size: 0.75rem;
    }

    .output-head {
        display: flex;
        align-items: center;
        gap: 0.5rem;
        margin-bottom: 0.25rem;
    }

    .role-tag {
        font-size: 0.625rem;
        padding: 0.0625rem 0.375rem;
        border-radius: 4px;
        border: 1px solid;
        font-weight: 600;
    }

    .output-title {
        font-weight: 600;
        color: #e2e8f0;
    }

    .output-summary {
        color: rgba(255, 255, 255, 0.7);
        margin: 0 0 0.25rem 0;
        line-height: 1.35;
    }

    .output-artifacts {
        display: flex;
        align-items: center;
        gap: 0.375rem;
        flex-wrap: wrap;
    }

    .art-label {
        font-size: 0.6875rem;
        color: rgba(255, 255, 255, 0.4);
    }

    .art-badge {
        font-size: 0.6875rem;
        background: rgba(0, 0, 0, 0.4);
        padding: 0.0625rem 0.375rem;
        border-radius: 3px;
        color: #94a3b8;
    }
</style>
