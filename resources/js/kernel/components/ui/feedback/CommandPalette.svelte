<!--
  CommandPalette — peluncur aksi cepat (paradigma VS Command Palette / ⌘K).
  Membungkus atom .dlabsos-cmdk*. commands = array { id, label, icon?, hint?,
  onRun? }. Filter client-side + navigasi keyboard (↑/↓/Enter/Esc). bind:open.
  Emit 'run' dengan command terpilih. Trigger global (⌘K) diserahkan ke konsumen.
  @dlabsos/ui.
-->
<script>
    import { createEventDispatcher, tick } from 'svelte';
    import { resolveIcon } from '../../icons.js';
    import { t } from '../../../lib/i18n/index.js';

    export let commands = [];
    export let open = false;
    export let placeholder = null;

    const dispatch = createEventDispatcher();
    let query = '';
    let index = 0;
    let inputEl;

    $: filtered = commands.filter((c) => c.label.toLowerCase().includes(query.trim().toLowerCase()));
    $: if (index >= filtered.length) index = 0;

    $: if (open) focusInput();
    async function focusInput() {
        await tick();
        inputEl?.focus();
    }

    function run(cmd) {
        if (!cmd) return;
        cmd.onRun?.(cmd);
        dispatch('run', cmd);
        open = false;
        query = '';
    }
    function onKey(e) {
        if (e.key === 'ArrowDown') { e.preventDefault(); index = Math.min(filtered.length - 1, index + 1); }
        else if (e.key === 'ArrowUp') { e.preventDefault(); index = Math.max(0, index - 1); }
        else if (e.key === 'Enter') { e.preventDefault(); run(filtered[index]); }
        else if (e.key === 'Escape') { e.preventDefault(); open = false; }
    }
</script>

{#if open}
    <div class="dlabsos-cmdk">
        <input
            bind:this={inputEl}
            class="dlabsos-cmdk-input"
            type="text"
            placeholder={placeholder ?? $t('ui.commandPalette.placeholder')}
            bind:value={query}
            on:keydown={onKey}
        />
        <div class="dlabsos-cmdk-list">
            {#each filtered as cmd, i}
                {@const IconCmp = typeof cmd.icon === 'string' ? resolveIcon(cmd.icon) : cmd.icon}
                <button
                    class="dlabsos-cmdk-item"
                    class:is-active={i === index}
                    type="button"
                    on:mouseenter={() => (index = i)}
                    on:click={() => run(cmd)}
                >
                    {#if IconCmp}<svelte:component this={IconCmp} size={15} strokeWidth={1.7} />{/if}
                    <span style="flex:1">{cmd.label}</span>
                    {#if cmd.hint}<span class="dlabsos-muted">{cmd.hint}</span>{/if}
                </button>
            {:else}
                <div class="dlabsos-empty">{$t('ui.commandPalette.empty')}</div>
            {/each}
        </div>
    </div>
{/if}

<style>
    @layer dlabsos.components {
    /* CommandPalette. */
    .dlabsos-cmdk {
        width: 32rem;
        max-width: calc(100vw - 2rem);
        background: var(--dlabsos-panel-bg);
        border: 1px solid var(--dlabsos-panel-border);
        border-radius: var(--dlabsos-radius-lg);
        box-shadow: var(--dlabsos-shadow-lg);
        overflow: hidden;
    }
    .dlabsos-cmdk-input {
        width: 100%;
        box-sizing: border-box;
        border: none;
        border-bottom: 1px solid var(--dlabsos-divider);
        background: transparent;
        padding: var(--dlabsos-space-4);
        font-size: var(--dlabsos-fs-md);
        color: var(--dlabsos-text);
        outline: none;
    }
    /* Input telanjang di dalam komposit — tak dapat focus ring global. */
    .dlabsos-cmdk-input:focus { box-shadow: none; border-color: transparent; border-bottom-color: var(--dlabsos-divider); }
    .dlabsos-cmdk-list { max-height: 18rem; overflow-y: auto; padding: var(--dlabsos-space-1); }
    .dlabsos-cmdk-item {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-2);
        width: 100%;
        padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
        border: none;
        background: transparent;
        color: var(--dlabsos-text);
        border-radius: var(--dlabsos-radius-sm);
        cursor: pointer;
        text-align: left;
        font-size: var(--dlabsos-fs-sm);
    }
    .dlabsos-cmdk-item.is-active { background: var(--dlabsos-surface-hover); }
    }
</style>
