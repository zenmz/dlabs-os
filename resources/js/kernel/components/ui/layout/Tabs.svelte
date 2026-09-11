<!--
  Tabs — bar tab horizontal. Membungkus atom .dlabsos-tabs/.dlabsos-tab (app.css).
  `tabs` = array string ATAU { value, label }. `bind:active` menyimpan value tab
  terpilih. Panel konten diurus konsumen (mis. {#if active === 'x'}). @dlabsos/ui.
-->
<script>
    export let tabs = [];
    export let active = undefined;

    $: normalized = tabs.map((t) =>
        typeof t === 'object' && t !== null ? { value: t.value, label: t.label ?? t.value } : { value: t, label: String(t) }
    );
    $: if (active === undefined && normalized.length) active = normalized[0].value;
</script>

<div class="dlabsos-tabs" role="tablist">
    {#each normalized as t}
        <button
            class="dlabsos-tab"
            class:is-active={active === t.value}
            role="tab"
            aria-selected={active === t.value}
            type="button"
            on:click={() => (active = t.value)}
        >
            {t.label}
        </button>
    {/each}
</div>

<style>
    @layer dlabsos.components {
        /* Tabs — bar tab horizontal + underline aktif. */
        .dlabsos-tabs {
            display: flex;
            gap: var(--dlabsos-space-1);
            border-bottom: 1px solid var(--dlabsos-divider);
        }
        .dlabsos-tab {
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            border: none;
            background: transparent;
            color: var(--dlabsos-text-muted);
            cursor: pointer;
            font-size: var(--dlabsos-fs-md);
            border-bottom: 2px solid transparent;
            margin-bottom: -1px;
        }
        .dlabsos-tab:hover { color: var(--dlabsos-text); }
        .dlabsos-tab.is-active { color: var(--dlabsos-blue); border-bottom-color: var(--dlabsos-blue); }
    }
</style>
