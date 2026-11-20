// Own identity and preferences (runes).
//   myId            : our P2P endpoint_id (64-hex)
//   nickname        : presence/mDNS broadcast handle (P2pService::presenceNickname)
//   delegateEnabled : HUMAN→AI proxy toggle ("reply while I am away")
// Kept apart from the conversation engine: zero coupling to threads/receipts.

import { tSync } from '@dlabsos/i18n';

const tr = (key, params) => tSync(key, params, 'dchat');

export function createIdentityStore({ svc, toast }) {
    const emitToast = (m) => toast?.(m);

    let myId = $state(null);
    let nickname = $state('');
    let delegateEnabled = $state(false);

    let statusUnsub = null;

    // Boot: resolve identity + config. status.subscribe keeps myId current when the daemon reconnects (endpointId can appear late when the first identity() fails).
    async function boot() {
        statusUnsub = svc.status.subscribe((s) => { if (s.endpointId) myId = s.endpointId; });
        myId = await svc.identity();
        try { nickname = (await svc.getConfig())?.nickname || ''; } catch (_) {}
        try { delegateEnabled = !!(await svc.getDelegateConfig())?.enabled; } catch (_) {}
        return myId;
    }
    function stop() { if (statusUnsub) statusUnsub(); statusUnsub = null; }

    async function updateNickname(name) {
        const trimmed = (name || '').trim();
        if (!trimmed) return;
        try {
            await svc.setNickname(trimmed);
            nickname = trimmed;
            emitToast({ message: tr('store.nicknameUpdated') });
        } catch (_) {
            emitToast({ message: tr('store.nicknameFailed'), variant: 'danger' });
        }
    }
    async function updateDelegateEnabled(enabled) {
        try {
            await svc.setDelegateEnabled(enabled);
            delegateEnabled = enabled;
            emitToast({ message: tr(enabled ? 'store.assistantProxyOn' : 'store.assistantProxyOff') });
        } catch (_) {
            emitToast({ message: tr('store.assistantProxyFailed'), variant: 'danger' });
        }
    }
    // QR trust-binding nonce; called by SettingsDialog on every open/refresh of its own QR.
    function issueQrNonce() { return svc.trust.issueQrNonce(); }

    return {
        get myId() { return myId; },
        get nickname() { return nickname; },
        get delegateEnabled() { return delegateEnabled; },
        boot, stop, updateNickname, updateDelegateEnabled, issueQrNonce,
    };
}
