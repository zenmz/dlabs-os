// Resolves an `open_intent {slug, args}` to a plugin window target.
const SLUG = /^[a-z0-9][a-z0-9_.-]{0,63}$/;

/**
 * @param {unknown} intent  `{slug, args?}` from a ScheduleSource item or a package
 * @returns {{kind: 'window', pluginSlug: string, args: object} | null}
 */
export function resolveIntent(intent) {
    if (!intent || typeof intent !== 'object' || typeof intent.slug !== 'string' || !SLUG.test(intent.slug)) {
        return null;
    }
    if (intent.slug.includes('.')) {
        return null;
    }
    const args = intent.args && typeof intent.args === 'object' && !Array.isArray(intent.args) ? intent.args : {};

    return { kind: 'window', pluginSlug: intent.slug, args };
}
