// Role of one DChat window, from its kernel record: only the main window answers calls and marks messages read.
export const SHARE_KEY_PREFIX = 'share:';

export function windowRole(record) {
    const key = record?.instanceKey ?? null;
    if (key === null) return 'main';
    if (typeof key === 'string' && key.startsWith(SHARE_KEY_PREFIX)) return 'share';
    return 'secondary';
}

/** Args left on a non-share window once its stray `share` request is moved to a share window of its own. */
export function withoutShare(args) {
    if (!args || typeof args !== 'object' || Array.isArray(args) || !('share' in args)) return args ?? null;
    const { share: _share, ...rest } = args;
    return Object.keys(rest).length ? rest : null;
}
