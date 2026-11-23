// A candidate the remote side can actually reach from outside: server-reflexive (public address via STUN) or relayed (TURN).
export function isReachableCandidate(candidate) {
    return / typ (srflx|relay)\b/.test(String(candidate?.candidate ?? ''));
}

/**
 * Resolves as soon as the connection has one reachable candidate, gathering completes, or `timeoutMs` passes.
 * The answerer starts connectivity checks the moment it sets its local description, so every extra wait before
 * the answer leaves its checks bouncing off the caller's NAT; one public address is all the caller needs to open it.
 */
export function waitFirstReachable(pc, timeoutMs) {
    if (!pc || pc.iceGatheringState === 'complete') return Promise.resolve('complete');
    return new Promise((resolve) => {
        let settled = false;
        const finish = (reason) => {
            if (settled) return;
            settled = true;
            clearTimeout(timer);
            pc.removeEventListener('icecandidate', onCandidate);
            pc.removeEventListener('icegatheringstatechange', onGathering);
            resolve(reason);
        };
        const onCandidate = (e) => { if (isReachableCandidate(e.candidate)) finish('reachable'); };
        const onGathering = () => { if (pc.iceGatheringState === 'complete') finish('complete'); };
        const timer = setTimeout(() => finish('timeout'), timeoutMs);
        pc.addEventListener('icecandidate', onCandidate);
        pc.addEventListener('icegatheringstatechange', onGathering);
    });
}
