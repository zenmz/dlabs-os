<!-- One list for every reminder that fell due while the workspace was closed. -->
<script>
    import { Button, Row } from '@dlabsos/ui';

    export let t;
    export let reminders = [];
    export let describe = () => '';
    export let close = () => {};
</script>

<div class="dcalendar-missed">
    {#each reminders as r (`${r.event_id}|${r.occurrence_start}|${r.offset_minutes}`)}
        <Row title={r.title} description={describe(r)} />
    {/each}
</div>

<div class="dlabsos-modal-actions">
    <Button type="submit" variant="primary" on:click={() => close(true)}>{$t('missed.ok')}</Button>
</div>

<style>
    .dcalendar-missed {
        max-height: 20rem;
        overflow-y: auto;
    }
</style>
