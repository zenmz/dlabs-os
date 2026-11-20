<!-- Calendar preferences; every field already has a working default, so this only narrows or adjusts. -->
<script>
    import { Field, Select, Toggle, Button, SettingsList, Row } from '@dlabsos/ui';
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
    let timed = String(prefs.reminders.timed[0] ?? '');
    let allDay = String(prefs.reminders.all_day[0] ?? '');
    let hours = Object.fromEntries([0, 1, 2, 3, 4, 5, 6].map((d) => {
        const h = prefs.working_hours[String(d)];
        return [d, { on: !!h, start: h?.start ?? '09:00', end: h?.end ?? '17:00' }];
    }));
    let error = '';
    let busy = false;

    $: zoneOptions = [{ value: '', label: $t('settings.zoneBrowser') }, ...zones];
    $: weekStartOptions = [{ value: '', label: $t('settings.weekStartLocale') }, ...weekdays.map((w) => ({ value: String(w.day), label: w.label }))];
    $: timedOptions = [{ value: '', label: $t('reminder.none') }, ...TIMED_OFFSETS.map((o) => ({ value: String(o), label: reminderLabel(o, false, $t) }))];
    $: allDayOptions = [{ value: '', label: $t('reminder.none') }, ...ALL_DAY_OFFSETS.map((o) => ({ value: String(o), label: reminderLabel(o, true, $t) }))];

    async function submit() {
        error = '';
        busy = true;
        try {
            await onSubmit({
                timezone: timezone || null,
                week_start: weekStart === '' ? null : Number(weekStart),
                reminders: { timed: timed === '' ? [] : [Number(timed)], all_day: allDay === '' ? [] : [Number(allDay)] },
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
    <Field label={$t('settings.reminderTimed')}><Select bind:value={timed} options={timedOptions} /></Field>
    <Field label={$t('settings.reminderAllDay')}><Select bind:value={allDay} options={allDayOptions} /></Field>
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
</style>
