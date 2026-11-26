# DChat calls and media infra

WebRTC calls, ringtone, PiP, secure-context rules, HTTPS/TURN infra. Read when touching `CallPanel.svelte`, `lib/media.js` or call notification.

## Call model

Media is WebRTC in the browser; signaling goes over the core signal ALPN, ICE from `/api/p2p/ice`. iroh never carries media.

Signal event `signal`, field `data.t`: `offer{sdp,kind}` (`camera`|`screen`|`voice`) · `answer{sdp}` · `ice{candidate}` · `reoffer{sdp}` · `reject` · `bye`.

`CallPanel.svelte` state machine: `incoming` → accept → `connecting` → `active` (+ `ringing` on the caller). Never auto-answers; timeouts (unanswered, connect failure, unrecoverable drop) go to a failed state. `ThreadHeader` (1:1): voice (`phone`), video (`video`), screen share (`monitor-up`, one-way).

**Candidate timing and the one ICE restart.** The answerer starts connectivity checks the moment it sets its local description, and those checks are dropped by the caller's NAT until the caller has sent something to the answerer. So the two sides send different amounts up front:

- The **offer** waits for gathering to finish (max 3 s): the callee has not started anything yet, so bundling every candidate costs nothing.
- The **answer** goes out with the first public candidate (`srflx`/`relay`, max 1 s, `lib/callIce.js::waitFirstReachable`); the rest trickle as `ice`. Waiting for full gathering here left the answerer's checks hitting a closed NAT for seconds, which made Mac → Windows calls hang in "Connecting" while Windows → Mac connected.
- The **caller** restarts ICE once if it is not connected 10 s after the answer, or when the connection reports `failed`: `createOffer({iceRestart:true})` sent as `reoffer`, answered with a normal `answer`. By then the caller's NAT has already sent to the answerer, so the new checks get through. `reoffer` is a separate type because `stores/view.svelte.js` rejects any `offer` that arrives during a call; peers without this handler ignore it and the call fails on the normal connect timeout.
- On failure the panel logs `[dchat-call]` as a JSON string (mode, `restarted`, ICE states, candidate types, pair states) so it can be copied whole.

## Rules

- **Secure context REQUIRED.** `getUserMedia`/`getDisplayMedia` need HTTPS or `localhost`; on `http://IP:port` `navigator.mediaDevices` is `undefined`. `lib/media.js::callSupportReason(kind)` disables `ThreadHeader` buttons with a tooltip; `CallPanel.getLocalMedia`/`mediaErr` throw a clear message. Remote access: single-origin HTTPS (below) or tunnel to `http://localhost`.
- **Voice**: `getUserMedia({audio:true,video:false})`; avatar stage, remote audio via a `hidden` video element, no camera button; PiP shows the avatar.
- **Ringtone** (`lib/ringtone.js`): WebAudio-synthesized; ringback on the caller during `ringing`, tone on the receiver during `incoming`; stops on `active`/`ended`/`failed`/unmount; silent if autoplay is blocked.
- **Incoming call with the window CLOSED**: `frontend/notify/calls.js` (from `boot.js`) listens to `signal`. If a DChat window exists, no-op; else a transient high-priority `ctx.notify` banner/desktop notification for 30 s (`RING_TIMEOUT_MS`) + PENDING offer; without permission, or when nothing visible was shown, it opens the window; click opens DChat, `App.svelte` drains it (`takePendingCallOffer`) → `onCallSignal`. ICE arriving before mount can be missed.
- **PiP on blur (active call)**: `CallPanel.onRemoteStream`; `stores/view.svelte.js` holds `remoteStream` + `windowInactive` and shows `PipCall.svelte` via `ctx.ui.pip`. PiP video is deliberately muted (audio stays in `CallPanel`). Its close chrome only hides it; hang-up is the `PipCall.svelte` button. Hidden PiP returns only after another focus→blur.
- **Blurred toast**: `ctx.ui.toast()` with "Open" (dedup focuses the window), sticky 30 s, closed on connect, focus or end.

## Media infra

- **Single-origin HTTPS**: Caddy (`.deploy/docker/Caddyfile`, supervisor program `caddy` via `frankenphp`) proxies app + p2pd (`/__p2pd`) + metricsd (`/__metricsd`) under TLS `:5443`, removing mixed content and CORS. Opt-in overlay `docker-compose.https.yml` (daemon base RELATIVE). Cert is Caddy's internal CA (SAN `PUBLIC_HOST`): trust the root or accept once.
- **TURN (coturn)** for symmetric NAT/CGNAT: `P2pService::iceServers()` adds time-limited entries (`use-auth-secret`: `username="<expiry>:<label>"`, `credential=base64(HMAC-SHA1(secret,username))`) when `P2P_TURN_URLS` + `P2P_TURN_SECRET` are set. The secret never reaches the browser. See `config/p2p.php` (`turn`).
