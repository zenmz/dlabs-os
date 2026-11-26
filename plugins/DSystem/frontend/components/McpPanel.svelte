<script>
    import { onMount } from 'svelte';
    import { scopedT } from '@dlabsos/i18n';
    import { SettingsList, Row, Toggle, EmptyState, Button } from '@dlabsos/ui';

    export let api;

    const t = scopedT('dsystem');

    let loading = true;
    let error = '';
    let globalEnabled = true;
    let tools = [];
    let clients = null;
    let activeClientTab = 'claude';
    let copiedKey = '';

    $: groups = groupTools(tools);

    onMount(load);

    async function load() {
        loading = true;
        error = '';
        try {
            const data = await api.getMcp();
            globalEnabled = data.globalEnabled;
            tools = data.tools ?? [];
            clients = data.clients ?? null;
        } catch (e) {
            error = e.message;
        } finally {
            loading = false;
        }
    }

    function groupTools(list) {
        const map = new Map();
        for (const tool of list) {
            if (!map.has(tool.group)) map.set(tool.group, []);
            map.get(tool.group).push(tool);
        }
        return [...map.entries()];
    }

    async function toggleGlobal(enabled) {
        const prev = globalEnabled;
        globalEnabled = enabled;
        try {
            const data = await api.updateMcp({ globalEnabled: enabled });
            globalEnabled = data.globalEnabled;
            tools = data.tools ?? [];
            clients = data.clients ?? clients;
        } catch (e) {
            globalEnabled = prev;
            error = e.message;
        }
    }

    async function toggleTool(tool, enabled) {
        const prevTools = tools;
        tools = tools.map((t) => (t.name === tool.name ? { ...t, enabled } : t));
        try {
            const data = await api.updateMcp({ tool: tool.name, enabled });
            globalEnabled = data.globalEnabled;
            tools = data.tools ?? [];
            clients = data.clients ?? clients;
        } catch (e) {
            tools = prevTools;
            error = e.message;
        }
    }

    async function copySnippet(key, text) {
        if (!text) return;
        try {
            await navigator.clipboard.writeText(text);
            copiedKey = key;
            setTimeout(() => {
                if (copiedKey === key) copiedKey = '';
            }, 2000);
        } catch {
            // ignore clipboard permission failure
        }
    }

    function parameterCount(tool) {
        const props = tool?.inputSchema?.properties;
        return props && typeof props === 'object' ? Object.keys(props).length : 0;
    }
</script>

<header class="dsys-header"><h2>MCP</h2></header>

{#if error}
    <div class="dsys-error">{error}</div>
{/if}

{#if loading}
    <EmptyState compact>{$t('common.loading')}</EmptyState>
{:else}
    <SettingsList>
        <Row title={$t('mcp.activeServersTitle')} description={$t('mcp.activeServersDescription')}>
            <svelte:fragment slot="trailing">
                <Toggle checked={globalEnabled} on:change={(e) => toggleGlobal(e.target.checked)} />
            </svelte:fragment>
        </Row>
    </SettingsList>

    {#if clients}
        <div class="dsys-mcp-clients-card">
            <div class="dsys-mcp-clients-header">
                <div>
                    <h3 class="dsys-mcp-clients-title">{$t('mcp.clientsTitle')}</h3>
                    <p class="dsys-mcp-clients-desc">{$t('mcp.clientsDescription')}</p>
                </div>
                <div class="dsys-mcp-tabs">
                    <button
                        type="button"
                        class="dsys-mcp-tab-btn"
                        class:is-active={activeClientTab === 'claude'}
                        on:click={() => (activeClientTab = 'claude')}
                    >
                        Claude Code
                    </button>
                    <button
                        type="button"
                        class="dsys-mcp-tab-btn"
                        class:is-active={activeClientTab === 'cursor'}
                        on:click={() => (activeClientTab = 'cursor')}
                    >
                        Cursor
                    </button>
                    <button
                        type="button"
                        class="dsys-mcp-tab-btn"
                        class:is-active={activeClientTab === 'antigravity'}
                        on:click={() => (activeClientTab = 'antigravity')}
                    >
                        Antigravity
                    </button>
                </div>
            </div>

            <div class="dsys-mcp-snippet-box">
                {#if activeClientTab === 'claude'}
                    <pre class="dsys-mcp-code"><code>{clients.snippets?.claudeCode}</code></pre>
                    <div class="dsys-mcp-snippet-actions">
                        <Button
                            size="sm"
                            variant="secondary"
                            on:click={() => copySnippet('claude', clients.snippets?.claudeCode)}
                        >
                            {copiedKey === 'claude' ? $t('mcp.copied') : $t('mcp.copyCommand')}
                        </Button>
                    </div>
                {:else if activeClientTab === 'antigravity'}
                    <pre class="dsys-mcp-code"><code>{clients.snippets?.antigravity}</code></pre>
                    <div class="dsys-mcp-snippet-actions">
                        <Button
                            size="sm"
                            variant="secondary"
                            on:click={() => copySnippet('antigravity', clients.snippets?.antigravity)}
                        >
                            {copiedKey === 'antigravity' ? $t('mcp.copied') : $t('mcp.copyCommand')}
                        </Button>
                    </div>
                {:else}
                    <pre class="dsys-mcp-code"><code>{clients.snippets?.cursorJson}</code></pre>
                    <div class="dsys-mcp-snippet-actions">
                        <Button
                            size="sm"
                            variant="secondary"
                            on:click={() => copySnippet('cursor', clients.snippets?.cursorJson)}
                        >
                            {copiedKey === 'cursor' ? $t('mcp.copied') : $t('mcp.copyConfig')}
                        </Button>
                    </div>
                {/if}
            </div>
        </div>
    {/if}

    {#if !tools.length}
        <EmptyState compact>{$t('mcp.emptyTools')}</EmptyState>
    {:else}
        <div class="dsys-mcp-groups" class:is-muted={!globalEnabled}>
            {#each groups as [group, groupTools] (group)}
                <div class="dsys-mcp-group">
                    <h3 class="dsys-mcp-group-title">{group}</h3>
                    <SettingsList>
                        {#each groupTools as tool (tool.name)}
                            {@const count = parameterCount(tool)}
                            <Row title={tool.title || tool.name} description={tool.description}>
                                <svelte:fragment slot="badges">
                                    <span class="dsys-mcp-name">{tool.name}</span>
                                    {#if count > 0}
                                        <span class="dsys-mcp-params">
                                            {$t('mcp.viewParameters', { count })}
                                        </span>
                                    {/if}
                                </svelte:fragment>
                                <svelte:fragment slot="trailing">
                                    <Toggle
                                        checked={tool.enabled}
                                        disabled={!globalEnabled}
                                        on:change={(e) => toggleTool(tool, e.target.checked)}
                                    />
                                </svelte:fragment>
                            </Row>
                        {/each}
                    </SettingsList>
                </div>
            {/each}
        </div>
    {/if}
{/if}

<style>
    .dsys-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        margin-bottom: 0.6rem;
    }
    .dsys-header h2 {
        font-size: 0.85rem;
        font-weight: 700;
        margin: 0;
        color: var(--dlabsos-text);
    }
    .dsys-error {
        color: var(--dlabsos-danger);
        font-size: 0.75rem;
        margin: 0 0 0.5rem;
    }
    .dsys-mcp-clients-card {
        background: var(--dlabsos-surface, #ffffff);
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.08));
        border-radius: var(--dlabsos-radius-md, 8px);
        padding: 0.75rem 0.9rem;
        margin-top: 0.75rem;
    }
    .dsys-mcp-clients-header {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        gap: 0.75rem;
        margin-bottom: 0.6rem;
        flex-wrap: wrap;
    }
    .dsys-mcp-clients-title {
        font-size: 0.75rem;
        font-weight: 600;
        margin: 0 0 0.2rem;
        color: var(--dlabsos-text);
    }
    .dsys-mcp-clients-desc {
        font-size: 0.68rem;
        margin: 0;
        color: var(--dlabsos-text-muted);
    }
    .dsys-mcp-tabs {
        display: flex;
        gap: 0.3rem;
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.03));
        padding: 2px;
        border-radius: var(--dlabsos-radius-sm, 6px);
    }
    .dsys-mcp-tab-btn {
        background: transparent;
        border: none;
        font-size: 0.65rem;
        font-weight: 500;
        padding: 0.2rem 0.5rem;
        border-radius: var(--dlabsos-radius-sm, 4px);
        color: var(--dlabsos-text-muted);
        cursor: pointer;
        transition: all 0.15s ease;
    }
    .dsys-mcp-tab-btn.is-active {
        background: var(--dlabsos-surface, #ffffff);
        color: var(--dlabsos-text);
        box-shadow: 0 1px 2px rgba(0, 0, 0, 0.06);
    }
    .dsys-mcp-snippet-box {
        position: relative;
        background: var(--dlabsos-bg-muted, #f8fafc);
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.06));
        border-radius: var(--dlabsos-radius-sm, 6px);
        padding: 0.6rem;
        display: flex;
        flex-direction: column;
        gap: 0.5rem;
    }
    .dsys-mcp-code {
        margin: 0;
        font-family: var(--dlabsos-font-mono, monospace);
        font-size: 0.68rem;
        line-height: 1.4;
        white-space: pre-wrap;
        word-break: break-all;
        color: var(--dlabsos-text);
        max-height: 120px;
        overflow-y: auto;
    }
    .dsys-mcp-snippet-actions {
        display: flex;
        justify-content: flex-end;
    }
    .dsys-mcp-groups {
        display: flex;
        flex-direction: column;
        gap: 0.9rem;
        margin-top: 0.9rem;
    }
    .dsys-mcp-groups.is-muted {
        opacity: 0.55;
    }
    .dsys-mcp-group-title {
        font-size: 0.68rem;
        font-weight: 700;
        text-transform: uppercase;
        letter-spacing: 0.04em;
        color: var(--dlabsos-text-muted);
        margin: 0 0 0.35rem;
    }
    .dsys-mcp-name {
        font-size: 0.65rem;
        font-family: var(--dlabsos-font-mono, monospace);
        color: var(--dlabsos-text-muted);
    }
    .dsys-mcp-params {
        font-size: 0.62rem;
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.04));
        padding: 0.1rem 0.35rem;
        border-radius: 4px;
        color: var(--dlabsos-text-muted);
    }
</style>
