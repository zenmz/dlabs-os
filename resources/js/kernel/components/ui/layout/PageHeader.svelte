<!--
  PageHeader — header row for views/pages with title and action slot. @dlabsos/ui.
-->
<script>
    export let title = '';
    export let nav = true;
</script>

<header class="dlabsos-page-header">
    {#if title}
        <h1 class="dlabsos-page-header-title">{title}</h1>
    {/if}
    <slot />
</header>

<style>
    .dlabsos-page-header {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-3, 0.75rem);
        padding: var(--dlabsos-space-2, 0.5rem) var(--dlabsos-space-4, 1rem);
    }
    .dlabsos-page-header-title {
        font-size: var(--dlabsos-fs-md, 1rem);
        font-weight: 600;
        margin: 0;
    }
</style>
