<!-- A project member's meeting proposal: the owner picks one slot (clashes marked) or declines; only the chosen slot goes back. -->
<script>
    import { Button, Radio, Checkbox, Badge, Muted } from '@dlabsos/ui';

    export let t;
    export let proposal;
    export let timeFmt;
    export let onAccept = async () => {};
    export let onDecline = async () => {};
    export let close = () => {};

    let choice = String(Math.max(0, proposal.candidates.findIndex((c) => !c.conflict)));
    let share = false;
    let error = '';
    let busy = false;

    const range = (c) => `${timeFmt.format(Date.parse(c.start))} – ${timeFmt.format(Date.parse(c.end))}`;

    async function run(fn) {
        error = '';
        busy = true;
        try {
            await fn();
            close(true);
        } catch (e) {
            error = e.message;
        } finally {
            busy = false;
        }
    }
</script>

<div class="dcalendar-proposal">
    <Muted as="p" text={$t('proposals.from', { minutes: proposal.duration_minutes })} />
    {#each proposal.candidates as c, i}
        <div class="dcalendar-proposal-row">
            <Radio bind:group={choice} value={String(i)} label={range(c)} />
            {#if c.conflict}<Badge variant="warn">{$t('proposals.conflict')}</Badge>{/if}
        </div>
    {/each}
    {#if proposal.can_share}
        <Checkbox bind:checked={share} label={$t('proposals.share')} />
    {/if}
    {#if error}<div class="dlabsos-modal-error">{error}</div>{/if}
</div>

<div class="dlabsos-modal-actions">
    <Button variant="danger-outline" disabled={busy} on:click={() => run(onDecline)}>{$t('proposals.decline')}</Button>
    <span class="dcalendar-proposal-spacer"></span>
    <Button on:click={() => close(false)}>{$t('action.cancel')}</Button>
    <Button type="submit" variant="primary" loading={busy} on:click={() => run(() => onAccept(Number(choice), share))}>{$t('proposals.accept')}</Button>
</div>

<style>
    .dcalendar-proposal {
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-2);
    }
    .dcalendar-proposal-row {
        display: flex;
        align-items: center;
        gap: var(--dlabsos-space-2);
    }
    .dcalendar-proposal-spacer { flex: 1; }
</style>
