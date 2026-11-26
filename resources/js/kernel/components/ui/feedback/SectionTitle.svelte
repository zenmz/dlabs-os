<!-- SectionTitle: bold heading above a group (e.g. a <SettingsList>). Style: .dlabsos-section-title in app.css; text via `text` or slot. Part of @dlabsos/ui. -->
<script>
    export let text = '';
    let className = '';
    export { className as class };
</script>

<div class="dlabsos-section-title {className}" {...$$restProps}>
    {#if text}{text}{:else}<slot />{/if}
</div>
