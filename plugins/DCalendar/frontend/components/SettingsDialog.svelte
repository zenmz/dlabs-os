<!-- Calendar preferences; every field already has a working default, so this only narrows or adjusts. -->
<script>
    import { Field, Select, Toggle, Button, SettingsList, Row, Chip } from '@dlabsos/ui';
    import { ALL_DAY_OFFSETS, TIMED_OFFSETS, reminderLabel } from '../lib/reminders.js';

    export let t;
    export let prefs;
    export let zones = [];
    export let weekdays = [];
    export let onSubmit = async () => {};
    export let close = () => {};

    const HOURS = Array.from({ length: 48 }, (_, i) => `${String(Math.floor(i / 2)).padStart(2, '0')}:${i % 2 ? '30' : '00'}`);

    let timezone = prefs.timezone ?? '';
    let weekStart = prefs.week_start === null ? '' : String(prefs.week_start);
    const MAX_REMINDERS = 5;
    let timed = [...prefs.reminders.timed];
    let allDay = [...prefs.reminders.all_day];
    let hours = Object.fromEntries([0, 1, 2, 3, 4, 5, 6].map((d) => {
        const h = prefs.working_hours[String(d)];
        return [d, { on: !!h, start: h?.start ?? '09:00', end: h?.end ?? '17:00' }];
    }));
    let error = '';
    let busy = false;

    $: zoneOptions = [{ value: '', label: $t('settings.zoneBrowser') }, ...zones];
    $: weekStartOptions = [{ value: '', label: $t('settings.weekStartLocale') }, ...weekdays.map((w) => ({ value: String(w.day), label: w.label }))];
    $: timedOptions = TIMED_OFFSETS.filter((o) => !timed.includes(o)).map((o) => ({ value: String(o), label: reminderLabel(o, false, $t) }));
    $: allDayOptions = ALL_DAY_OFFSETS.filter((o) => !allDay.includes(o)).map((o) => ({ value: String(o), label: reminderLabel(o, true, $t) }));

    function picked(e) {
        const v = Number(e.currentTarget.value);
        e.currentTarget.value = '';
        return Number.isNaN(v) ? null : v;
    }
    function addTimed(e) {
        const v = picked(e);
        if (v !== null) timed = [...timed, v].sort((a, b) => a - b);
    }
    function addAllDay(e) {
        const v = picked(e);
        if (v !== null) allDay = [...allDay, v].sort((a, b) => a - b);
    }

    async function submit() {
        error = '';
        busy = true;
        try {
            await onSubmit({
                timezone: timezone || null,
                week_start: weekStart === '' ? null : Number(weekStart),
                reminders: { timed, all_day: allDay },
                working_hours: Object.fromEntries(Object.entries(hours).map(([d, h]) => [d, h.on ? { start: h.start, end: h.end } : null])),
            });
            close(true);
        } catch (e) {
            error = e.message;
        } finally {
            busy = false;
        }
    }
</script>

<div class="dcalendar-settings">
    <Field label={$t('settings.timezone')}><Select bind:value={timezone} options={zoneOptions} /></Field>
    <Field label={$t('settings.weekStart')}><Select bind:value={weekStart} options={weekStartOptions} /></Field>
    <Field label={$t('settings.reminderTimed')}>
        <div class="dcalendar-settings-chips">
            {#each timed as r (r)}
                <Chip label={reminderLabel(r, false, $t)} removable on:remove={() => (timed = timed.filter((x) => x !== r))} />
            {/each}
            {#if timed.length < MAX_REMINDERS && timedOptions.length}
                <Select value="" options={timedOptions} placeholder={$t('reminder.add')} on:change={addTimed} />
            {/if}
        </div>
    </Field>
    <Field label={$t('settings.reminderAllDay')}>
        <div class="dcalendar-settings-chips">
            {#each allDay as r (r)}
                <Chip label={reminderLabel(r, true, $t)} removable on:remove={() => (allDay = allDay.filter((x) => x !== r))} />
            {/each}
            {#if allDay.length < MAX_REMINDERS && allDayOptions.length}
                <Select value="" options={allDayOptions} placeholder={$t('reminder.add')} on:change={addAllDay} />
            {/if}
        </div>
    </Field>
    <Field label={$t('settings.workingHours')}>
        <SettingsList>
            {#each weekdays as wd (wd.day)}
                <Row title={wd.label}>
                    <svelte:fragment slot="trailing">
                        <Toggle bind:checked={hours[wd.day].on} />
                        {#if hours[wd.day].on}
                            <Select bind:value={hours[wd.day].start} options={HOURS} />
                            <Select bind:value={hours[wd.day].end} options={HOURS} />
                        {:else}
                            <span class="dcalendar-settings-off">{$t('settings.dayOff')}</span>
                        {/if}
                    </svelte:fragment>
                </Row>
            {/each}
        </SettingsList>
    </Field>
    {#if error}<div class="dlabsos-modal-error">{error}</div>{/if}
</div>

<div class="dlabsos-modal-actions">
    <Button on:click={() => close(false)}>{$t('action.cancel')}</Button>
    <Button type="submit" variant="primary" loading={busy} on:click={submit}>{$t('action.save')}</Button>
</div>

<style>
    .dcalendar-settings {
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-3);
        max-height: 70vh;
        overflow-y: auto;
    }
    .dcalendar-settings-off { color: var(--dlabsos-text-muted); }
    .dcalendar-settings-chips {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: var(--dlabsos-space-2);
    }
</style>
