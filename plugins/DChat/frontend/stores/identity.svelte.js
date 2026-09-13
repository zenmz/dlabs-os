// stores/identity.svelte.js — identitas & preferensi diri (runes).
//   myId            : endpoint_id P2P kita (64-hex)
//   nickname        : handle broadcast presence/mDNS (P2pService::presenceNickname)
//   delegateEnabled : toggle proxy AI HUMAN→AI ("balas saat aku away")
// Sengaja dipisah dari mesin percakapan — nol kopling ke thread/receipt.
// deps: { svc, toast }.

export function createIdentityStore({ svc, toast }) {
    const emitToast = (m) => toast?.(m);

    let myId = $state(null);
    let nickname = $state('');
    let delegateEnabled = $state(false);

    let statusUnsub = null;

    // Boot: resolve identity + config. status.subscribe menjaga myId ter-update kalau daemon
    // reconnect (endpointId bisa telat muncul saat identity() pertama gagal).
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
            emitToast({ message: 'Nickname diperbarui' });
        } catch (_) {
            emitToast({ message: 'Gagal memperbarui nickname', variant: 'danger' });
        }
    }
    async function updateDelegateEnabled(enabled) {
        try {
            await svc.setDelegateEnabled(enabled);
            delegateEnabled = enabled;
            emitToast({ message: enabled ? 'Proxy asisten diaktifkan' : 'Proxy asisten dimatikan' });
        } catch (_) {
            emitToast({ message: 'Gagal mengubah pengaturan proxy asisten', variant: 'danger' });
        }
    }
    // Nonce QR trust-binding — dipanggil SettingsDialog tiap buka/refresh QR sendiri.
    function issueQrNonce() { return svc.trust.issueQrNonce(); }

    return {
        get myId() { return myId; },
        get nickname() { return nickname; },
        get delegateEnabled() { return delegateEnabled; },
        boot, stop, updateNickname, updateDelegateEnabled, issueQrNonce,
    };
}
