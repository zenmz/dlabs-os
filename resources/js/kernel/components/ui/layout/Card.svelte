<!--
  Card — permukaan solid ber-border. Membungkus atom .dlabsos-card* (app.css).
  `title` mengisi header default; slot `header`/`footer` opsional override;
  `flush` menghapus padding body (mis. untuk <Table> penuh; tabel langsung di body
  melepas border/radius-nya dan sel pinggir sejajar inset header — app.css).
  `clickable` mengaktifkan interaktivitas & hover state; `selected` menandai seleksi aktif. @dlabsos/ui.
-->
<script>
    import { createEventDispatcher } from 'svelte';

    export let title = '';
    export let flush = false;
    export let clickable = false;
    export let selected = false;

    let klass = '';
    export { klass as class };

    const dispatch = createEventDispatcher();

    function handleClick(e) {
        if (clickable) {
            dispatch('click', e);
        }
    }

    function handleKeydown(e) {
        if (clickable && (e.key === 'Enter' || e.key === ' ')) {
            e.preventDefault();
            dispatch('click', e);
        }
    }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div
    class="dlabsos-card {klass}"
    class:is-clickable={clickable}
    class:is-selected={selected}
    role={clickable ? 'button' : undefined}
    tabindex={clickable ? 0 : undefined}
    aria-pressed={clickable && selected ? true : undefined}
    on:click={handleClick}
    on:keydown={handleKeydown}
    {...$$restProps}
>
    {#if $$slots.header}
        <div class="dlabsos-card-header"><slot name="header" /></div>
    {:else if title}
        <div class="dlabsos-card-header">{title}</div>
    {/if}
    <div class="dlabsos-card-body" class:is-flush={flush}><slot /></div>
    {#if $$slots.footer}
        <div class="dlabsos-card-footer"><slot name="footer" /></div>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .dlabsos-card {
            background: var(--dlabsos-panel-bg);
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            box-shadow: var(--dlabsos-shadow-sm);
            overflow: hidden;
            transition: border-color 0.15s ease, background-color 0.15s ease, box-shadow 0.15s ease;
        }

        .dlabsos-card.is-clickable {
            cursor: pointer;
            text-align: left;
            user-select: none;
        }

        .dlabsos-card.is-clickable:hover {
            border-color: var(--dlabsos-panel-border-strong, var(--dlabsos-text-dim));
            background: var(--dlabsos-hover-bg);
        }

        .dlabsos-card.is-selected {
            border-color: var(--dlabsos-blue);
            background: rgb(var(--dlabsos-blue-rgb) / 0.05);
            box-shadow: 0 0 0 1px var(--dlabsos-blue), var(--dlabsos-shadow-sm);
        }

        .dlabsos-card-header {
            padding: var(--dlabsos-space-3) var(--dlabsos-space-4);
            border-bottom: 1px solid var(--dlabsos-divider);
            font-weight: 600;
            font-size: var(--dlabsos-fs-md);
        }

        .dlabsos-card-body {
            padding: var(--dlabsos-space-4);
        }

        .dlabsos-card-body.is-flush {
            padding: 0;
        }

        .dlabsos-card-footer {
            padding: var(--dlabsos-space-3) var(--dlabsos-space-4);
            border-top: 1px solid var(--dlabsos-divider);
            background: var(--dlabsos-panel-bg-muted);
        }
    }
</style>
