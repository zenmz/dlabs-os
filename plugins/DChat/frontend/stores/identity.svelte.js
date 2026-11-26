// Own identity and preferences (runes).
//   myId            : our P2P endpoint_id (64-hex)
//   nickname        : presence/mDNS broadcast handle (P2pService::presenceNickname)
//   delegateMode    : when the assistant may reply to contacts (off | away | always)
//   delegateAbout   : what the assistant may tell contacts about the owner
//   delegateProgress: whether it may tell project members the progress of shared projects
// Kept apart from the conversation engine: zero coupling to threads/receipts.

import { tSync } from '@dlabsos/i18n';

const tr = (key, params) => tSync(key, params, 'dchat');

export function createIdentityStore({ svc, toast }) {
    const emitToast = (m) => toast?.(m);

    let myId = $state(null);
    let nickname = $state('');
    let delegateMode = $state('off');
    let delegateAbout = $state('');
    let delegateProgress = $state(false);

    let statusUnsub = null;

    // Boot: resolve identity + config. status.subscribe keeps myId current when the daemon reconnects (endpointId can appear late when the first identity() fails).
    async function boot() {
        statusUnsub = svc.status.subscribe((s) => { if (s.endpointId) myId = s.endpointId; });
        myId = await svc.identity();
        try { nickname = (await svc.getConfig())?.nickname || ''; } catch (_) {}
        await loadDelegate();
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
    function applyDelegate(config) {
        delegateMode = config?.mode || 'off';
        delegateAbout = config?.about || '';
        delegateProgress = !!config?.progress;
    }
    async function loadDelegate() {
        try { applyDelegate(await svc.getDelegateConfig()); return true; } catch (_) { return false; }
    }
    async function updateDelegate(changes) {
        try {
            applyDelegate(await svc.setDelegateConfig(changes));
            emitToast({ message: tr('store.assistantProxySaved') });
            return true;
        } catch (_) {
            emitToast({ message: tr('store.assistantProxyFailed'), variant: 'danger' });
            return false;
        }
    }
    // QR trust-binding nonce; called by SettingsDialog on every open/refresh of its own QR.
    function issueQrNonce() { return svc.trust.issueQrNonce(); }

    return {
        get myId() { return myId; },
        get nickname() { return nickname; },
        get delegateMode() { return delegateMode; },
        get delegateAbout() { return delegateAbout; },
        get delegateProgress() { return delegateProgress; },
        boot, stop, updateNickname, loadDelegate, updateDelegate, issueQrNonce,
    };
}
