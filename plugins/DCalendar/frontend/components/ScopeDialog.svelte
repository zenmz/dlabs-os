<!-- Asks which occurrences a change to a repeating event applies to; resolves 'this' | 'following' | 'all', or false. -->
<script>
    import { Button, Radio } from '@dlabsos/ui';

    export let t;
    export let close = () => {};

    let scope = 'this';
</script>

<div class="dcalendar-scope">
    {#each ['this', 'following', 'all'] as value}
        <Radio bind:group={scope} {value} label={$t(`scope.${value}`)} />
    {/each}
</div>

<div class="dlabsos-modal-actions">
    <Button on:click={() => close(false)}>{$t('action.cancel')}</Button>
    <Button type="submit" variant="primary" on:click={() => close(scope)}>{$t('action.save')}</Button>
</div>

<style>
    .dcalendar-scope {
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-2);
    }
</style>
