<script>
    import { onMount } from 'svelte';
    import { scopedT } from '@dlabsos/i18n';
    import { SettingsList, Row, Toggle, EmptyState } from '@dlabsos/ui';

    export let api;

    const t = scopedT('dsystem');

    let loading = true;
    let error = '';
    let globalEnabled = true;
    let tools = [];

    $: groups = groupTools(tools);

    onMount(load);

    async function load() {
        loading = true;
        error = '';
        try {
            const data = await api.getMcp();
            globalEnabled = data.globalEnabled;
            tools = data.tools ?? [];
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
        } catch (e) {
            tools = prevTools;
            error = e.message;
        }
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

    {#if !tools.length}
        <EmptyState compact>{$t('mcp.emptyTools')}</EmptyState>
    {:else}
        <div class="dsys-mcp-groups" class:is-muted={!globalEnabled}>
            {#each groups as [group, groupTools] (group)}
                <div class="dsys-mcp-group">
                    <h3 class="dsys-mcp-group-title">{group}</h3>
                    <SettingsList>
                        {#each groupTools as tool (tool.name)}
                            <Row title={tool.title || tool.name} description={tool.description}>
                                <svelte:fragment slot="badges">
                                    <span class="dsys-mcp-name">{tool.name}</span>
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
</style>
