// Reminder offsets are minutes before the start; negative all-day offsets fall on the day itself (-540 = 09:00).
export const TIMED_OFFSETS = [0, 5, 10, 15, 30, 60, 120, 1440];
export const ALL_DAY_OFFSETS = [-540, 900, 2340];

export function reminderLabel(offset, allDay, t) {
    if (allDay && offset === -540) return t('reminder.morning');
    if (offset === 0) return t('reminder.atStart');
    if (allDay) return t('reminder.days', { n: Math.ceil(offset / 1440) });
    if (offset % 1440 === 0) return t('reminder.days', { n: offset / 1440 });
    if (offset % 60 === 0) return t('reminder.hours', { n: offset / 60 });
    return t('reminder.minutes', { n: offset });
}
