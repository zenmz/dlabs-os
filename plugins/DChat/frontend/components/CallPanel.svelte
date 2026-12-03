<script>
    // WebRTC call/screen-share panel (BETA). Media flows browser↔browser over RTCPeerConnection; SDP/ICE signaling rides core P2P (svc.signal / on('signal')).
    import { onMount, onDestroy } from 'svelte';
    import { Button, Icon } from '@dlabsos/ui';
    import * as ringtone from '../lib/ringtone.js';
    import { mediaBlockedMessage, desktopPrivacyPane, openPrivacySettings } from '../lib/media.js';
    import { isReachableCandidate, waitFirstReachable, summarizeCandidates, sdpCandidateLines } from '../lib/callIce.js';

    // What reached this side from the peer, so a failed call shows whether candidates ever arrived.
    const received = { answers: [], trickled: [], errors: [] };

    export let t;
    export let p2p;
    export let peer;
    export let peerName = '';
    export let mode = 'caller';    // 'caller' | 'callee'
    export let offer = null;
    export let kind = 'camera';    // 'camera' | 'screen' | 'voice'
    export let onClose = () => {};
    export let onRemoteStream = () => {};
    export let minimized = false;
    export let onMinimize = null;
    export let onExpand = () => {};

    const RING_TIMEOUT_MS = 30000;
    const CONNECT_TIMEOUT_MS = 45000;
    const RECONNECT_TIMEOUT_MS = 15000;

    let pc = null;
    let localStream = null;
    let localVideo, remoteVideo;
    let phase = mode === 'callee' ? 'incoming' : 'ringing';
    let statusText = mode === 'callee' ? $t('ui.call.incoming') : $t('ui.call.calling');
    let errorMsg = '';
    // Set when the OS refused camera/microphone in the desktop app: the failed call offers its settings pane.
    let blockedPane = null;
    let reconnecting = false;
    let hasRemote = false;
    let micOn = true;
    let camOn = true;
    let quality = null;
    let duration = 0;
    let unsub = null;
    let ringTimer = null;
    let connectTimer = null;
    let reconnectTimer = null;
    let endTimer = null;
    let durTimer = null;
    let qualTimer = null;
    const pendingIce = [];
    let remoteReady = false;
    let descSent = false;
    const heldIce = [];
    const ICE_GATHER_TIMEOUT_MS = 3000;
    const ANSWER_CANDIDATE_TIMEOUT_MS = 1000;
    const ICE_RESTART_AFTER_MS = 10000;
    let restartTimer = null;
    let restarted = false;

    $: initial = (peerName || '?').trim().charAt(0).toUpperCase() || '?';
    $: showStage = phase !== 'active' || kind === 'voice';
    $: compact = minimized && phase === 'active';
    $: screenCaller = kind === 'screen' && mode === 'caller';
    $: durLabel = `${Math.floor(duration / 60)}:${String(duration % 60).padStart(2, '0')}`;
    $: syncRingtone(phase);

    function syncRingtone(p) {
        if (p === 'ringing') ringtone.startRingback();
        else if (p === 'incoming') ringtone.startIncoming();
        else ringtone.stop();
    }

    async function getLocalMedia() {
        if (!navigator.mediaDevices) {
            const e = new Error('insecure-context');
            e.name = 'InsecureContextError';
            throw e;
        }
        if (kind === 'screen') return navigator.mediaDevices.getDisplayMedia({ video: true, audio: true });
        if (kind === 'voice') return navigator.mediaDevices.getUserMedia({ audio: true, video: false });
        return navigator.mediaDevices.getUserMedia({ video: true, audio: true });
    }

    function setupPc() {
        descSent = false;
        heldIce.length = 0;
        pc = new RTCPeerConnection({ iceServers: p2p.iceServers?.() ?? [] });
        pc.onicecandidate = (e) => {
            if (!e.candidate) return;
            if (descSent) p2p.signal(peer, { t: 'ice', candidate: e.candidate }).catch(() => {});
            else heldIce.push(e.candidate);
        };
        pc.ontrack = (e) => {
            if (remoteVideo) remoteVideo.srcObject = e.streams[0];
            hasRemote = true;
            onRemoteStream(e.streams[0]);
        };
        pc.onconnectionstatechange = () => {
            if (!pc) return;
            const s = pc.connectionState;
            if (s === 'connected') {
                clearTimeout(ringTimer);
                clearTimeout(connectTimer);
                clearTimeout(reconnectTimer);
                reconnecting = false;
                if (phase !== 'active') { phase = 'active'; startTimers(); }
                statusText = $t('ui.call.connected');
            } else if (s === 'disconnected') {
                reconnecting = true;
                statusText = $t('ui.call.reconnecting');
                clearTimeout(reconnectTimer);
                reconnectTimer = setTimeout(() => {
                    if (pc && pc.connectionState !== 'connected') fail($t('ui.call.connectionLost'));
                }, RECONNECT_TIMEOUT_MS);
            } else if (s === 'failed') {
                if (canRestart()) restartIce();
                else fail($t('ui.call.connectionLost'));
            }
        };
    }

    function mediaErr(e) {
        const name = e?.name || '';
        if (name === 'InsecureContextError' || (name === 'TypeError' && !navigator.mediaDevices)) {
            return $t('ui.call.needSecure');
        }
        if (name === 'NotAllowedError' || name === 'SecurityError') {
            if (kind === 'screen') return $t('ui.call.screenDenied');
            blockedPane = desktopPrivacyPane(kind);
            return mediaBlockedMessage($t, 'ui.call.mediaBlocked', 'ui.call.mediaBlockedDesktop');
        }
        if (name === 'NotFoundError' || name === 'DevicesNotFoundError') return $t('ui.call.mediaNotFound');
        return e?.message || $t('ui.call.mediaFailed');
    }

    async function attachLocal() {
        localStream = await getLocalMedia();
        if (localVideo) localVideo.srcObject = localStream;
        localStream.getTracks().forEach((t) => pc.addTrack(t, localStream));
        micOn = !!localStream.getAudioTracks().length;
        camOn = !!localStream.getVideoTracks().length;
    }

    async function startCaller() {
        phase = 'ringing';
        statusText = $t('ui.call.calling');
        try {
            setupPc();
            await attachLocal();
            const desc = await pc.createOffer();
            await pc.setLocalDescription(desc);
            await waitIceGathering();
            if (!pc) return;
            await p2p.signal(peer, { t: 'offer', sdp: pc.localDescription, kind });
            releaseHeldIce();
            ringTimer = setTimeout(() => { if (phase === 'ringing') fail($t('ui.call.noAnswer')); }, RING_TIMEOUT_MS);
        } catch (e) {
            fail(mediaErr(e));
        }
    }

    async function accept() {
        phase = 'connecting';
        statusText = $t('ui.call.connecting');
        try {
            setupPc();
            if (kind !== 'screen') await attachLocal();
            await pc.setRemoteDescription(offer.sdp);
            remoteReady = true;
            await flushIce();
            const desc = await pc.createAnswer();
            await pc.setLocalDescription(desc);
            await answerWithFirstReachable();
            if (!pc) return;
            await p2p.signal(peer, { t: 'answer', sdp: pc.localDescription });
            releaseHeldIce();
            armConnectTimer();
        } catch (e) {
            fail(mediaErr(e));
        }
    }

    // The answerer's checks start at setLocalDescription and bounce off the caller's NAT until the caller pings back,
    // so the answer goes out with the first public address instead of after full gathering; the rest trickles.
    async function answerWithFirstReachable() {
        if (!heldIce.some(isReachableCandidate)) await waitFirstReachable(pc, ANSWER_CANDIDATE_TIMEOUT_MS);
    }

    function canRestart() {
        return mode === 'caller' && !restarted && !!pc && phase !== 'active';
    }

    // One ICE restart from the caller: by now its NAT has already sent to the answerer, so the answerer's new checks get through.
    async function restartIce() {
        if (!canRestart()) return;
        restarted = true;
        clearTimeout(restartTimer);
        clearTimeout(reconnectTimer);
        reconnecting = false;
        statusText = $t('ui.call.connecting');
        try {
            descSent = false;
            remoteReady = false;
            pendingIce.length = 0;
            await logIceStats(pc, 'before-restart');
            await pc.setLocalDescription(await pc.createOffer({ iceRestart: true }));
            await answerWithFirstReachable();
            if (!pc) return;
            await p2p.signal(peer, { t: 'reoffer', sdp: pc.localDescription });
            releaseHeldIce();
            armConnectTimer();
        } catch (_) {
            fail($t('ui.call.connectionLost'));
        }
    }

    // Bundling candidates into the SDP keeps the call alive even when separate ICE signals are lost.
    function waitIceGathering() {
        const target = pc;
        if (!target || target.iceGatheringState === 'complete') return Promise.resolve();
        return new Promise((resolve) => {
            const done = () => {
                clearTimeout(timer);
                target.removeEventListener('icegatheringstatechange', check);
                resolve();
            };
            const check = () => { if (target.iceGatheringState === 'complete') done(); };
            const timer = setTimeout(done, ICE_GATHER_TIMEOUT_MS);
            target.addEventListener('icegatheringstatechange', check);
        });
    }

    // Gathering can outlive its timeout, so the sent SDP may miss candidates; duplicates are harmless.
    function releaseHeldIce() {
        descSent = true;
        for (const candidate of heldIce.splice(0)) {
            p2p.signal(peer, { t: 'ice', candidate }).catch(() => {});
        }
    }

    function logIceStats(target, stage) {
        return target.getStats().then((report) => {
            const count = (type) => {
                const byType = {};
                report.forEach((s) => {
                    if (s.type === type) byType[s.candidateType] = (byType[s.candidateType] || 0) + 1;
                });
                return byType;
            };
            const pairs = [];
            report.forEach((s) => { if (s.type === 'candidate-pair') pairs.push(s.state); });
            console.warn('[dchat-call]', JSON.stringify({
                stage,
                mode,
                restarted,
                iceConnectionState: target.iceConnectionState,
                iceGatheringState: target.iceGatheringState,
                local: count('local-candidate'),
                remote: count('remote-candidate'),
                pairs,
                remoteSdp: summarizeCandidates(sdpCandidateLines(target.remoteDescription?.sdp)),
                offer: mode === 'callee' ? summarizeCandidates(sdpCandidateLines(offer?.sdp?.sdp)) : undefined,
                answers: received.answers,
                trickled: summarizeCandidates(received.trickled),
                errors: received.errors,
            }));
        }).catch(() => {});
    }

    function armConnectTimer() {
        clearTimeout(connectTimer);
        connectTimer = setTimeout(() => { if (phase !== 'active') fail($t('ui.call.connectFailed')); }, CONNECT_TIMEOUT_MS);
    }

    function reject() {
        p2p.signal(peer, { t: 'reject' }).catch(() => {});
        cleanup();
        onClose();
    }

    function retry() {
        errorMsg = '';
        blockedPane = null;
        reconnecting = false;
        hasRemote = false;
        remoteReady = false;
        restarted = false;
        received.answers.length = 0;
        received.trickled.length = 0;
        received.errors.length = 0;
        pendingIce.length = 0;
        startCaller();
    }

    function fail(msg) {
        console.warn('[dchat-call] failed:', mode, phase, msg);
        errorMsg = msg;
        statusText = $t('ui.call.failed');
        phase = 'failed';
        clearAllTimers();
        const dead = pc;
        try { localStream?.getTracks().forEach((t) => t.stop()); } catch (_) {}
        if (dead) logIceStats(dead, 'failed').finally(() => { try { dead.close(); } catch (_) {} });
        pc = null;
        localStream = null;
        hasRemote = false;
        onRemoteStream(null);
    }

    async function flushIce() {
        while (pendingIce.length) {
            try { await pc.addIceCandidate(pendingIce.shift()); } catch (_) {}
        }
    }

    async function onSignal(evt) {
        if (evt.from !== peer) return;
        const d = evt.data || {};
        if (d.t === 'reject') {
            statusText = $t('ui.call.rejected');
            phase = 'ended';
            clearAllTimers();
            endTimer = setTimeout(() => { cleanup(); onClose(); }, 1500);
            return;
        }
        if (d.t === 'bye') {
            statusText = $t('ui.call.ended');
            phase = 'ended';
            clearAllTimers();
            endTimer = setTimeout(() => { cleanup(); onClose(); }, 1200);
            return;
        }
        if (!pc && d.t !== 'ice') return;
        try {
            if (d.t === 'answer') {
                received.answers.push(summarizeCandidates(sdpCandidateLines(d.sdp?.sdp)));
                await pc.setRemoteDescription(d.sdp);
                remoteReady = true;
                await flushIce();
                clearTimeout(ringTimer);
                if (phase === 'ringing') { phase = 'connecting'; statusText = $t('ui.call.connecting'); }
                armConnectTimer();
                if (mode === 'caller' && !restarted) {
                    clearTimeout(restartTimer);
                    restartTimer = setTimeout(() => { if (phase !== 'active') restartIce(); }, ICE_RESTART_AFTER_MS);
                }
            } else if (d.t === 'reoffer' && mode === 'callee') {
                descSent = false;
                await pc.setRemoteDescription(d.sdp);
                remoteReady = true;
                await flushIce();
                await pc.setLocalDescription(await pc.createAnswer());
                await answerWithFirstReachable();
                if (!pc) return;
                await p2p.signal(peer, { t: 'answer', sdp: pc.localDescription });
                releaseHeldIce();
                armConnectTimer();
            } else if (d.t === 'ice') {
                received.trickled.push(d.candidate?.candidate);
                if (remoteReady && pc) await pc.addIceCandidate(d.candidate);
                else pendingIce.push(d.candidate);
            }
        } catch (e) {
            received.errors.push(`${d.t}: ${e?.name ?? ''} ${e?.message ?? e}`.trim());
        }
    }

    function toggleMic() {
        const tracks = localStream?.getAudioTracks() || [];
        if (!tracks.length) return;
        micOn = !micOn;
        tracks.forEach((t) => (t.enabled = micOn));
    }

    function toggleCam() {
        const tracks = localStream?.getVideoTracks() || [];
        if (!tracks.length) return;
        camOn = !camOn;
        tracks.forEach((t) => (t.enabled = camOn));
    }

    function startTimers() {
        clearInterval(durTimer);
        clearInterval(qualTimer);
        durTimer = setInterval(() => (duration += 1), 1000);
        qualTimer = setInterval(pollQuality, 4000);
        pollQuality();
    }
    function clearAllTimers() {
        clearTimeout(ringTimer);
        clearTimeout(connectTimer);
        clearTimeout(reconnectTimer);
        clearTimeout(restartTimer);
        clearTimeout(endTimer);
        clearInterval(durTimer); durTimer = null;
        clearInterval(qualTimer); qualTimer = null;
    }

    async function pollQuality() {
        if (!pc) return;
        try {
            const stats = await pc.getStats();
            let pair = null;
            stats.forEach((r) => {
                if (r.type === 'candidate-pair' && r.state === 'succeeded' && (r.nominated || r.selected)) {
                    pair = pair || r;
                }
            });
            if (pair) {
                const local = stats.get(pair.localCandidateId);
                const remote = stats.get(pair.remoteCandidateId);
                const relay = local?.candidateType === 'relay' || remote?.candidateType === 'relay';
                quality = relay ? 'relay' : 'direct';
            }
        } catch (_) {}
    }

    function hangup() {
        p2p.signal(peer, { t: 'bye' }).catch(() => {});
        cleanup();
        onClose();
    }

    function cleanup() {
        clearAllTimers();
        ringtone.stop();
        try { localStream?.getTracks().forEach((t) => t.stop()); } catch (_) {}
        try { pc?.close(); } catch (_) {}
        pc = null;
        localStream = null;
    }

    onMount(() => {
        unsub = p2p.on('signal', onSignal);
        if (mode === 'caller') startCaller();
    });
    onDestroy(() => {
        if (unsub) unsub();
        cleanup();
    });
</script>

<div class="call" class:compact>
    <div class="call-head">
        <span class="call-badge">{$t('ui.call.beta')}</span>
        <span class="call-title">{kind === 'screen' ? $t('ui.call.titleScreen') : kind === 'voice' ? $t('ui.call.titleVoice') : $t('ui.call.title')}{peerName ? ' · ' + peerName : ''}</span>
        <span class="call-spacer"></span>
        {#if phase === 'active'}
            {#if quality}
                <span class="call-quality" title={quality === 'direct' ? $t('ui.call.qualityDirect') : $t('ui.call.qualityRelay')}>
                    {quality === 'direct' ? '🔒 direct' : '🛰 relay'}
                </span>
            {/if}
            <span class="call-dur" aria-label={$t('ui.call.duration')}>{durLabel}</span>
            {#if compact}
                <button class="call-ctl small" title={$t('ui.call.expand')} aria-label={$t('ui.call.expand')} on:click={onExpand}>
                    <Icon name="maximize" size={16} />
                </button>
            {:else if onMinimize}
                <button class="call-ctl small" title={$t('ui.call.minimizeHint')} aria-label={$t('ui.call.minimize')} on:click={onMinimize}>
                    <Icon name="minimize" size={16} />
                </button>
            {/if}
        {/if}
    </div>

    <div class="call-videos">
        <video class="remote" class:hidden={!hasRemote || screenCaller || kind === 'voice'} bind:this={remoteVideo} autoplay playsinline></video>
        <video
            bind:this={localVideo}
            autoplay playsinline muted
            class:main-video={screenCaller}
            class:local={kind === 'camera'}
            class:off={kind === 'camera' && !camOn}
            class:hidden={kind === 'voice' || (kind === 'screen' && !screenCaller)}
        ></video>

        {#if reconnecting && phase === 'active'}
            <div class="call-banner">{$t('ui.call.reconnecting')}</div>
        {/if}

        {#if showStage}
            <div class="call-stage">
                <div class="call-avatar" class:pulse={phase === 'ringing' || phase === 'incoming'}>{initial}</div>
                <div class="call-name">{peerName || $t('ui.call.peer')}</div>
                <div class="call-status" aria-live="polite">
                    {#if phase === 'failed'}⚠ {errorMsg}{:else}{statusText}{/if}
                </div>
                {#if phase === 'incoming'}
                    <div class="call-hint">
                        {#if kind === 'screen'}{$t('ui.call.hintScreen')}
                        {:else if kind === 'voice'}{$t('ui.call.hintVoice')}
                        {:else}{$t('ui.call.hintCamera')}{/if}
                    </div>
                {/if}
            </div>
        {/if}
    </div>

    <div class="call-actions">
        {#if phase === 'incoming'}
            <Button variant="danger" on:click={reject}><Icon name="phone-off" /> {$t('ui.call.reject')}</Button>
            <Button variant="primary" on:click={accept}><Icon name="phone" /> {$t('ui.call.accept')}</Button>
        {:else if phase === 'failed'}
            {#if blockedPane}
                <Button variant="primary" on:click={() => openPrivacySettings(blockedPane)}><Icon name="settings" /> {$t('ui.call.openSettings')}</Button>
            {/if}
            {#if mode === 'caller'}
                <Button variant="ghost" on:click={retry}><Icon name="rotate-cw" /> {$t('ui.call.retry')}</Button>
            {/if}
            <Button variant="danger" on:click={() => { cleanup(); onClose(); }}><Icon name="phone-off" /> {$t('ui.call.close')}</Button>
        {:else if phase === 'ended'}
            <Button variant="danger" on:click={() => { cleanup(); onClose(); }}><Icon name="phone-off" /> {$t('ui.call.close')}</Button>
        {:else}
            {#if kind !== 'screen'}
                <button class="call-ctl" class:muted={!micOn} aria-pressed={!micOn} title={micOn ? $t('ui.call.mute') : $t('ui.call.unmute')} on:click={toggleMic}>
                    <Icon name={micOn ? 'mic' : 'mic-off'} />
                </button>
            {/if}
            {#if kind === 'camera'}
                <button class="call-ctl" class:muted={!camOn} aria-pressed={!camOn} title={camOn ? $t('ui.call.camOff') : $t('ui.call.camOn')} on:click={toggleCam}>
                    <Icon name={camOn ? 'video' : 'video-off'} />
                </button>
            {/if}
            <Button variant="danger" on:click={hangup}><Icon name="phone-off" /> {phase === 'ringing' ? $t('ui.call.cancel') : $t('ui.call.close')}</Button>
        {/if}
    </div>
</div>

<style>
    @layer dlabsos.components {
        /* Fixed dark stage (not theme-aware): video overlay. */
        .call { position: absolute; inset: 0; z-index: 20; display: flex; flex-direction: column; background: #000; }
        .call-head { display: flex; align-items: center; gap: 0.5rem; padding: 0.5rem 0.75rem; color: #fff; font-size: 0.85rem; background: rgba(0,0,0,0.6); }
        .call-badge { background: var(--dlabsos-blue); color: #fff; font-size: 0.65rem; padding: 0.05rem 0.4rem; border-radius: var(--dlabsos-radius-sm); }
        .call-title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        .call-spacer { flex: 1; }
        .call-quality { font-size: 0.7rem; opacity: 0.85; }
        .call-dur { font-variant-numeric: tabular-nums; font-size: 0.8rem; opacity: 0.9; }
        .call-videos { flex: 1; position: relative; min-height: 0; }
        .remote { width: 100%; height: 100%; object-fit: contain; background: #111; }
        .remote.hidden { display: none; }
        .main-video { width: 100%; height: 100%; object-fit: contain; background: #111; }
        .hidden { display: none; }
        .local {
            position: absolute; right: 12px; bottom: 12px; width: 22%; max-width: 200px;
            border-radius: var(--dlabsos-radius-md); border: 2px solid rgba(255,255,255,0.3); object-fit: cover; background: #222;
        }
        .local.off { background: #333; }
        .call-banner {
            position: absolute; top: 12px; left: 50%; transform: translateX(-50%);
            background: rgba(0,0,0,0.7); color: #fff; font-size: 0.75rem; padding: 0.25rem 0.7rem; border-radius: var(--dlabsos-radius-full);
        }
        .call-stage {
            position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center;
            gap: 0.5rem; color: #fff; background: radial-gradient(circle at 50% 40%, #1a1a1a, #000); padding: 1rem; text-align: center;
        }
        .call-avatar {
            width: 88px; height: 88px; border-radius: var(--dlabsos-radius-full); display: grid; place-items: center;
            font-size: 2.2rem; font-weight: 700; color: #fff; background: rgb(var(--dlabsos-blue-rgb) / 0.85);
        }
        .call-avatar.pulse { animation: callpulse 1.4s ease-in-out infinite; }
        @keyframes callpulse {
            0%, 100% { box-shadow: 0 0 0 0 rgb(var(--dlabsos-blue-rgb) / 0.5); }
            50% { box-shadow: 0 0 0 16px rgb(var(--dlabsos-blue-rgb) / 0); }
        }
        @media (prefers-reduced-motion: reduce) { .call-avatar.pulse { animation: none; } }
        .call-name { font-size: 1.1rem; font-weight: 600; }
        .call-status { font-size: 0.85rem; opacity: 0.85; }
        .call-hint { font-size: 0.72rem; opacity: 0.6; max-width: 260px; }
        .call-actions { display: flex; align-items: center; justify-content: center; gap: 0.5rem; padding: 0.6rem; background: rgba(0,0,0,0.6); }
        .call-ctl {
            width: 42px; height: 42px; border-radius: var(--dlabsos-radius-full); border: none; cursor: pointer;
            display: grid; place-items: center; color: #fff; background: rgba(255,255,255,0.16);
        }
        .call-ctl:hover { background: rgba(255,255,255,0.26); }
        .call-ctl.muted { background: #fff; color: #111; }
        .call-ctl.small { width: 30px; height: 30px; }
        /* Compact strip sits above the thread; media stays mounted (off-screen, not display:none) so remote audio keeps playing. */
        .call.compact { position: relative; inset: auto; order: -1; flex: 0 0 auto; flex-direction: row; align-items: center; }
        .call.compact .call-head { flex: 1; min-width: 0; background: none; }
        .call.compact .call-videos { position: absolute; width: 1px; height: 1px; overflow: hidden; opacity: 0; pointer-events: none; }
        .call.compact .call-actions { padding: 0.3rem 0.6rem; background: none; }
        .call.compact .call-actions .call-ctl { width: 32px; height: 32px; }
    }
</style>
