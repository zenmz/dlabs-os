// Slugs the kernel itself handles; any other slug opens that plugin's window with the intent args.
const KERNEL_SLUGS = { 'core.tasks': 'tasks' };
const SLUG = /^[a-z0-9][a-z0-9_.-]{0,63}$/;

/**
 * @param {unknown} intent  `{slug, args?}` from a ScheduleSource item or a package
 * @returns {{kind: 'tasks', taskId: number|null} | {kind: 'window', pluginSlug: string, args: object} | null}
 */
export function resolveIntent(intent) {
    if (!intent || typeof intent !== 'object' || typeof intent.slug !== 'string' || !SLUG.test(intent.slug)) {
        return null;
    }
    const args = intent.args && typeof intent.args === 'object' && !Array.isArray(intent.args) ? intent.args : {};
    if (KERNEL_SLUGS[intent.slug] === 'tasks') {
        return { kind: 'tasks', taskId: Number.isSafeInteger(args.task) && args.task > 0 ? args.task : null };
    }
    if (intent.slug.includes('.')) {
        return null;
    }

    return { kind: 'window', pluginSlug: intent.slug, args };
}
