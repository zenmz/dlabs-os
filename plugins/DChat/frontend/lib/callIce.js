// A candidate the remote side can actually reach from outside: server-reflexive (public address via STUN) or relayed (TURN).
export function isReachableCandidate(candidate) {
    return / typ (srflx|relay)\b/.test(String(candidate?.candidate ?? ''));
}

/** Counts candidates by type in SDP text or candidate strings; `mdns` counts host addresses hidden behind `.local` names, which only resolve on the same LAN. */
export function summarizeCandidates(lines) {
    const counts = {};
    for (const line of lines) {
        const match = /candidate:\S+ \d+ \S+ \d+ (\S+) \d+ typ (\w+)/.exec(String(line ?? ''));
        if (!match) continue;
        counts[match[2]] = (counts[match[2]] ?? 0) + 1;
        if (match[1].endsWith('.local')) counts.mdns = (counts.mdns ?? 0) + 1;
    }
    return counts;
}

export function sdpCandidateLines(sdp) {
    return String(sdp ?? '').split(/\r?\n/).filter((line) => line.startsWith('a=candidate:'));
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
