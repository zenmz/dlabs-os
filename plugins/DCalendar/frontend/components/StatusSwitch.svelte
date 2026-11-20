<!-- Owner status switch shared by the DCalendar window and the Today card; core stores the status, this only picks it and its expiry. -->
<script>
    import { onDestroy, onMount } from 'svelte';
    import { DropdownMenu, PickerButton } from '@dlabsos/ui';
    import { warn } from '@dlabsos/kernel/lib/log.js';
    import { DOT, PRESENCE_CHANGED, STATUSES, defaultExpiry, expiryChoices, fetchPresence, presenceSource, setPresence } from '../lib/presence.js';

    // `t` must carry the status.* / until.* / source.* keys (both the plugin and the widget catalogs do).
    export let t;
    export let locale = undefined;
    export let tz = 'UTC';
    export let prefs = null;
    export let occurrences = [];
    export let nowMs = Date.now();
    export let onError = () => {};

    const POLL_MS = 60000;

    // bindable so the Today card can hold reminders while the owner is in focus
    export let presence = null;

    let pickedExpiry = null;
    let timer;
    // hidden until core answers: the presence API exists only once the agent mesh is switched on
    let available = false;

    $: timeFmt = new Intl.DateTimeFormat(locale, { hour: '2-digit', minute: '2-digit', timeZone: tz });
    $: choices = expiryChoices({ nowMs, tz, prefs, occurrences });
    $: expiry = choices.find((c) => c.key === pickedExpiry) ?? defaultExpiry(choices);
    $: current = presence?.presence ?? 'online';
    $: source = presenceSource(presence);
    $: sourceText = describe(source, $t, timeFmt);
    $: items = [
        { header: true, label: $t('status.header') },
        ...STATUSES.map((s) => ({ kind: 'status', value: s, label: $t(`status.${s}`), status: DOT[s], selected: presence?.manual?.status === s })),
        { separator: true },
        { header: true, label: $t('until.header') },
        ...choices.map((c) => ({
            kind: 'expiry',
            value: c.key,
            checked: c.key === expiry?.key,
            label: c.until ? $t(`until.${c.key}`, { time: timeFmt.format(c.until) }) : $t('until.changed'),
        })),
        ...(presence?.manual ? [{ separator: true }, { kind: 'clear', label: $t('status.clear') }] : []),
    ];

    function describe(src, tr, fmt) {
        if (!src) return '';
        if (src.kind === 'locked') return tr('source.locked');
        const until = src.until ? fmt.format(Date.parse(src.until)) : null;
        if (src.kind === 'manual') return until ? tr('source.manualUntil', { time: until }) : tr('source.manual');
        return until ? tr('source.calendarUntil', { time: until }) : tr('source.calendar');
    }

    async function refresh() {
        try {
            presence = await fetchPresence();
            available = true;
        } catch (e) {
            available = false;
            // a missing route will not appear without a deploy, so stop asking
            if (e.status === 404) clearInterval(timer);
            else warn('dcalendar', 'presence is not available', e);
        }
    }

    async function apply(status, choice) {
        try {
            presence = await setPresence(status, choice?.until ? new Date(choice.until).toISOString() : null);
        } catch (e) {
            onError(e);
        }
    }

    function onSelect(e) {
        const item = e.detail;
        if (item.kind === 'status') apply(item.value, expiry);
        else if (item.kind === 'clear') apply(null, null);
        else if (item.kind === 'expiry') {
            pickedExpiry = item.value;
            const choice = choices.find((c) => c.key === item.value);
            if (presence?.manual) apply(presence.manual.status, choice);
        }
    }

    const onChanged = (e) => (presence = e.detail ?? presence);

    onMount(() => {
        refresh();
        timer = setInterval(refresh, POLL_MS);
        window.addEventListener(PRESENCE_CHANGED, onChanged);
    });
    onDestroy(() => {
        clearInterval(timer);
        window.removeEventListener(PRESENCE_CHANGED, onChanged);
    });
</script>

{#if available}
    <DropdownMenu {items} align="end" on:select={onSelect}>
        <svelte:fragment slot="trigger">
            <PickerButton label={$t(`status.${current}`)} sublabel={sourceText} status={DOT[current]} />
        </svelte:fragment>
    </DropdownMenu>
{/if}
