<!-- Event form shown through ctx.ui.dialog; onSubmit/onDelete do the API work so server errors keep the dialog open. -->
<script>
    import { Field, Input, Textarea, Select, DatePicker, Toggle, SegmentedControl, Button, ButtonGroup, Radio, Stepper, Chip, Muted } from '@dlabsos/ui';
    import { ALL_DAY_OFFSETS, TIMED_OFFSETS, reminderLabel } from '../lib/reminders.js';
    import { addDays, daysBetween, hourToTime, timeToHour } from '../lib/time.js';

    export let t;
    export let form;
    export let isNew = true;
    export let projects = [];
    export let zones = [];
    export let weekdays = [];
    export let onSubmit = async () => {};
    export let onDelete = null;
    export let close = () => {};

    let error = '';
    let busy = false;

    const DAY_CODES = ['SU', 'MO', 'TU', 'WE', 'TH', 'FR', 'SA'];

    $: showAsOptions = ['busy', 'focus', 'free'].map((v) => ({ value: v, label: $t(`showAs.${v}`) }));
    $: visibilityOptions = ['private', 'shared'].map((v) => ({ value: v, label: $t(`visibility.${v}`) }));
    $: repeatOptions = ['none', 'daily', 'weekly', 'monthly', 'yearly'].map((v) => ({ value: v, label: $t(`repeat.${v}`) }));
    $: projectOptions = projects.map((p, i) => ({ value: String(i), label: p.title }));
    $: offsets = form.all_day ? ALL_DAY_OFFSETS : TIMED_OFFSETS;
    $: reminderOptions = offsets.filter((o) => !form.reminders.includes(o)).map((o) => ({ value: String(o), label: reminderLabel(o, form.all_day, $t) }));

    function minutesOf(date, time) {
        return daysBetween('2000-01-01', date) * 1440 + Math.round(timeToHour(time) * 60);
    }
    function fromMinutes(total) {
        const days = Math.floor(total / 1440);
        return { date: addDays('2000-01-01', days), time: hourToTime((total - days * 1440) / 60) };
    }
    // Moving the start keeps the duration, the way calendar apps behave.
    function onStartChange() {
        if (form.all_day) {
            const length = Math.max(0, daysBetween(form.prevStartDate, form.endDate));
            form.endDate = addDays(form.startDate, length);
        } else {
            const length = minutesOf(form.endDate, form.endTime) - minutesOf(form.prevStartDate, form.prevStartTime);
            const end = fromMinutes(minutesOf(form.startDate, form.startTime) + Math.max(length, 15));
            form.endDate = end.date;
            form.endTime = end.time;
        }
        form.prevStartDate = form.startDate;
        form.prevStartTime = form.startTime;
    }
    function onAllDayChange() {
        form.reminders = [];
        if (isNew) form.show_as = form.all_day ? 'free' : 'busy';
        if (form.all_day && form.endDate < form.startDate) form.endDate = form.startDate;
    }
    function onRepeatChange() {
        if (form.repeat === 'weekly' && form.byday.length === 0) {
            const [y, m, d] = form.startDate.split('-').map(Number);
            form.byday = [DAY_CODES[new Date(Date.UTC(y, m - 1, d)).getUTCDay()]];
        }
    }
    function toggleDay(code) {
        form.byday = form.byday.includes(code) ? form.byday.filter((d) => d !== code) : [...form.byday, code];
    }
    function addReminder(e) {
        const v = Number(e.currentTarget.value);
        if (!Number.isNaN(v)) form.reminders = [...form.reminders, v].sort((a, b) => a - b);
        e.currentTarget.value = '';
    }

    async function submit() {
        error = '';
        busy = true;
        try {
            if ((await onSubmit(form)) !== false) close(true);
        } catch (e) {
            error = e.message;
        } finally {
            busy = false;
        }
    }
    async function remove() {
        error = '';
        try {
            if (await onDelete()) close(true);
        } catch (e) {
            error = e.message;
        }
    }
</script>

<div class="dcalendar-form">
    <Field label={$t('field.title')} required>
        <Input bind:value={form.title} data-autofocus maxlength="255" />
    </Field>

    <Toggle bind:checked={form.all_day} label={$t('field.allDay')} on:change={onAllDayChange} />

    {#if form.all_day}
        <div class="dcalendar-form-row">
            <Field label={$t('field.startDate')}><DatePicker bind:value={form.startDate} on:change={onStartChange} /></Field>
            <Field label={$t('field.endDate')}><DatePicker bind:value={form.endDate} min={form.startDate} /></Field>
        </div>
    {:else}
        <div class="dcalendar-form-row">
            <Field label={$t('field.start')}>
                <div class="dcalendar-form-pair">
                    <DatePicker bind:value={form.startDate} on:change={onStartChange} />
                    <DatePicker type="time" bind:value={form.startTime} on:change={onStartChange} />
                </div>
            </Field>
            <Field label={$t('field.end')}>
                <div class="dcalendar-form-pair">
                    <DatePicker bind:value={form.endDate} min={form.startDate} />
                    <DatePicker type="time" bind:value={form.endTime} />
                </div>
            </Field>
        </div>
        <Field label={$t('field.timezone')}><Select bind:value={form.tzid} options={zones} /></Field>
    {/if}

    <div class="dcalendar-form-row">
        <Field label={$t('field.repeat')}><Select bind:value={form.repeat} options={repeatOptions} on:change={onRepeatChange} /></Field>
        {#if form.repeat !== 'none'}
            <Field label={$t('field.interval')}>
                <div class="dcalendar-form-pair">
                    <Stepper bind:value={form.interval} min={1} max={99} />
                    <Muted text={$t(`interval.${form.repeat}`)} />
                </div>
            </Field>
        {/if}
    </div>
    {#if form.repeat === 'weekly'}
        <Field label={$t('field.weekdays')}>
            <ButtonGroup>
                {#each weekdays as wd}
                    <Button pressed={form.byday.includes(DAY_CODES[wd.day])} on:click={() => toggleDay(DAY_CODES[wd.day])}>{wd.label}</Button>
                {/each}
            </ButtonGroup>
        </Field>
    {/if}
    {#if form.repeat !== 'none'}
        <Field label={$t('field.ends')}>
            <div class="dcalendar-form-ends">
                <Radio bind:group={form.ends} value="never" label={$t('ends.never')} />
                <div class="dcalendar-form-pair">
                    <Radio bind:group={form.ends} value="count" label={$t('ends.count')} />
                    <Stepper bind:value={form.count} min={1} max={1000} disabled={form.ends !== 'count'} />
                    <Muted text={$t('ends.countSuffix')} />
                </div>
                <div class="dcalendar-form-pair">
                    <Radio bind:group={form.ends} value="until" label={$t('ends.until')} />
                    <DatePicker bind:value={form.until} min={form.startDate} disabled={form.ends !== 'until'} />
                </div>
            </div>
        </Field>
    {/if}

    <Field label={$t('field.showAs')}><SegmentedControl bind:value={form.show_as} options={showAsOptions} /></Field>

    <Field label={$t('field.visibility')}>
        {#if projects.length}
            <SegmentedControl bind:value={form.visibility} options={visibilityOptions} />
            {#if form.visibility === 'shared'}
                <Select bind:value={form.projectIndex} options={projectOptions} placeholder={$t('field.project')} />
            {/if}
        {:else}
            <Muted text={$t('visibility.private')} />
            <Muted as="p" text={$t('visibility.noProjects')} />
        {/if}
    </Field>

    <Field label={$t('field.reminders')}>
        <div class="dcalendar-form-chips">
            {#each form.reminders as r (r)}
                <Chip label={reminderLabel(r, form.all_day, $t)} removable on:remove={() => (form.reminders = form.reminders.filter((x) => x !== r))} />
            {/each}
            {#if form.reminders.length < 5 && reminderOptions.length}
                <Select value="" options={reminderOptions} placeholder={$t('reminder.add')} on:change={addReminder} />
            {/if}
        </div>
    </Field>

    <Field label={$t('field.location')}><Input bind:value={form.location} maxlength="255" /></Field>
    <Field label={$t('field.notes')}><Textarea bind:value={form.notes} rows="3" /></Field>

    {#if error}<div class="dlabsos-modal-error">{error}</div>{/if}
</div>

<div class="dlabsos-modal-actions">
    {#if !isNew && onDelete}
        <Button variant="danger-outline" on:click={remove}>{$t('action.delete')}</Button>
    {/if}
    <span class="dcalendar-form-spacer"></span>
    <Button on:click={() => close(false)}>{$t('action.cancel')}</Button>
    <Button type="submit" variant="primary" loading={busy} on:click={submit}>{$t('action.save')}</Button>
</div>

<style>
    .dcalendar-form {
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-3);
        max-height: 70vh;
        overflow-y: auto;
    }
    .dcalendar-form-row {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: var(--dlabsos-space-3);
    }
    .dcalendar-form-pair,
    .dcalendar-form-chips {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: var(--dlabsos-space-2);
    }
    .dcalendar-form-ends {
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-2);
    }
    .dcalendar-form-spacer { flex: 1; }
</style>
