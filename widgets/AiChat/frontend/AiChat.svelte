<script>
    import { onMount, onDestroy, tick } from 'svelte';
    import { watchPending } from './agents/pendingWatch.js';
    import { fly } from 'svelte/transition';
    import { cubicOut } from 'svelte/easing';
    import { get } from 'svelte/store';
    import { followTurn } from './turnPoller.js';
    import { activeSessionIdFor, appendMessage, chatState, completeTurn, createSession, setPendingTurn, deleteSession, clearSessions, scopeKey, selectSession, setEffort, setModel } from './chatStore.js';
    import ClaudeLogo from './ClaudeLogo.svelte';
    import ContextUsageChart from './ContextUsageChart.svelte';
    import { Modal, SettingsList, Row, Field, Input, Select, Textarea, Meter, Button, Icon, EmptyState, Toggle, Badge, Alert, CodeBlock } from '@dlabsos/ui';
    import InfoTooltip from '@dlabsos/kernel/components/InfoTooltip.svelte';
    import { safeRenderer, escapeHtml } from '@dlabsos/kernel/lib/markdown.js';
    import { composerKeydown } from '@dlabsos/kernel/lib/formKeys.js';

    // no direct kernel imports and no hardcoded API URL, for package portability: dialogs via ctx.ui, base URL via ctx.apiBase
    export let ctx;
    // embedded: mounted by another app through ctx.assistant, always open, history limited to `scope` ({provider, ref, label})
    export let embedded = false;
    export let scope = null;
    // what the host app has selected inside the scope (e.g. a task); sent each turn, not part of the session key
    export let focus = null;
    export let onTurnEnd = null;

    const t = ctx.t;
    const confirm = ctx.ui.confirm;
    const API_BASE = ctx.apiBase;

    // the embedded copy stays quiet: the overlay already announces new items
    const pending = watchPending(API_BASE, (n) => !embedded && ctx.ui.toast({
        message: $t('aiChat.agentsNew', { count: n }),
        action: { label: $t('aiChat.agentsOpen'), onClick: () => openAgents('approvals') },
    }));
    onDestroy(() => pending.stop());

    // MEMORY.md / PERSONA.md changes held back because member data entered the chat during that turn
    let peerReview = [];

    async function loadPeerReview() {
        try {
            const res = await fetch(`${API_BASE}/peer-review`, { headers: { Accept: 'application/json' } });
            peerReview = res.ok ? ((await res.json()).items ?? []) : peerReview;
        } catch {
            // shown on the next check
        }
    }

    async function decidePeerReview(id, action) {
        try {
            await fetch(`${API_BASE}/peer-review/${encodeURIComponent(id)}/${action}`, { method: 'POST', headers: { Accept: 'application/json' } });
        } finally {
            loadPeerReview();
        }
    }

    // held memory changes are reviewed in the overlay; an embed only shows its own chat
    onMount(() => {
        if (!embedded) loadPeerReview();
    });

    $: myScope = embedded ? scope : null;
    $: activeId = activeSessionIdFor($chatState, myScope);

    function openAgents(tab = 'approvals') {
        ctx.openWindow({ pluginSlug: 'ai-chat-agents', title: $t('aiChat.agents'), width: 960, height: 640, args: { tab } });
    }

    // marked loads lazily to stay out of the kernel boot bundle; until ready, messages render as escaped raw text.
    // markedReady is passed into renderMarkdown in the template so Svelte tracks it.
    let marked = null;
    let markedReady = false;

    // the template calls these inline inside #each, so they re-run for ALL messages on every keystroke; cache by text
    const mdCache = new Map();
    const chartCache = new Map();

    // raw HTML from the model is not trusted: foreign tags show as literal text (kernel/lib/markdown.js),
    // never stripped, since stripping swallows surrounding sentences
    function renderMarkdown(text, ready = markedReady) {
        const key = text ?? '';
        if (!ready || !marked) return escapeHtml(key);
        if (mdCache.has(key)) return mdCache.get(key);
        const html = marked.parse(key);
        mdCache.set(key, html);
        return html;
    }

    // the /context reply's "Estimated usage by category" table is extracted and drawn with ContextUsageChart
    function extractContextChart(text) {
        const key = text ?? '';
        if (chartCache.has(key)) return chartCache.get(key);
        const result = computeContextChart(key);
        chartCache.set(key, result);
        return result;
    }

    function computeContextChart(text) {
        const match = /### Estimated usage by category\n\n((?:\|.*\n?)+)/.exec(text ?? '');
        if (!match) return null;

        const lines = match[1].trim().split('\n').slice(2); // drop the header and "---" separator rows
        const data = lines
            .map((line) => {
                const cells = line.split('|').map((c) => c.trim()).filter((c) => c !== '');
                if (cells.length < 3) return null;
                const percent = parseFloat(cells[2]);
                if (Number.isNaN(percent)) return null;
                return { category: cells[0], tokensStr: cells[1], percent };
            })
            .filter(Boolean);

        if (data.length === 0) return null;

        return {
            data,
            before: text.slice(0, match.index).trim(),
            after: text.slice(match.index + match[0].length).trim(),
        };
    }

    const DEFAULT_EFFORT = 'medium';

    let rootEl;
    let inputEl;
    let bodyEl;
    // true once the user scrolls up, so auto-scroll-to-bottom does not drag them away from old messages
    let hasUserScrolled = false;
    let focused = embedded;
    let view = 'chat'; // 'chat' | 'history'
    let draft = '';

    // MEMORY.md maintained by the assistant; loaded when the modal opens and saved with the main Save button
    let memoryContent = '';
    let memoryDraft = '';
    let memoryLoading = false;
    $: memoryDirty = memoryDraft !== memoryContent;

    // PERSONA.md lives in the workspace (not a DB Setting) so the assistant can edit it itself; empty = default identity
    let personaContent = '';
    let personaDraft = '';
    let personaLoading = false;
    $: personaDirty = personaDraft !== personaContent;
    let sending = false;
    let isMultiline = false;
    let singleLineHeight = 0;
    let lastInputHeight = null; // last applied height in px, for a smooth autoGrow transition
    // filled from /models (the agent platform's own list); empty until it answers
    let models = [];
    let defaultModel = '';
    let efforts = ['low', 'medium', 'high', 'xhigh', 'max'];
    let modelMenuOpen = false;
    let modelMenuView = 'main'; // 'main' | 'effort'
    let modelTriggerEl;

    // "/" commands (headless-safe CLI built-ins plus skills from AiChatService::listCommands()) for the autocomplete dropdown
    let commands = [];
    let commandActiveIndex = 0;
    let commandMenuDismissed = false;

    // edited in `settingsDraft`, a copy of `settingsData`, so Cancel discards changes without refetching
    $: providerOptions = Object.entries(settingsDraft?.providers ?? {}).map(([value, p]) => ({
        value,
        label: p.reason === 'needs_own_login' ? $t('aiChat.providerNeedsLogin', { label: p.label }) : !p.available ? $t('aiChat.providerMissing', { label: p.label }) : p.daemon?.experimental ? $t('aiChat.providerExperimental', { label: p.label }) : p.label,
    }));
    let settingsOpen = false;
    let settingsLoading = false;
    let settingsSaving = false;
    let settingsError = '';
    let settingsData = null;
    let settingsDraft = null;
    $: modelOptions = settingsDraft?.providers?.[settingsDraft.default_provider]?.models ?? [];

    // loaded on mount (not only when Settings opens) so per-message costs can format as Rp from the start
    let usagePrefs = { currency: 'usd', usd_to_idr_rate: 16300 };

    // prefs defaults to the saved usagePrefs; the settings modal passes settingsDraft to preview before saving
    function formatCost(usd, prefs = usagePrefs) {
        const n = Number(usd) || 0;
        if (prefs.currency === 'idr') {
            const idr = n * (Number(prefs.usd_to_idr_rate) || 0);
            return `Rp${Math.round(idr).toLocaleString('id-ID')}`;
        }
        return `$${n.toFixed(n > 0 && n < 0.01 ? 4 : 2)}`;
    }

    function formatTokens(n) {
        const v = Number(n) || 0;
        return v >= 1000 ? `${(v / 1000).toFixed(1)}k` : String(v);
    }

    async function openSettings() {
        settingsOpen = true;
        settingsLoading = true;
        settingsError = '';
        try {
            const res = await fetch(`${API_BASE}/settings`);
            const data = await res.json();
            settingsData = data;
            settingsDraft = {
                enabled: !!data.enabled,
                rate_per_minute: data.rate_per_minute,
                daily_cost_cap: data.daily_cost_cap,
                currency: data.currency,
                usd_to_idr_rate: data.usd_to_idr_rate,
                default_provider: data.default_provider,
                default_model: data.providers?.[data.default_provider]?.default_model ?? '',
                system_message: data.system_message ?? '',
                providers: data.providers,
            };
        } catch {
            settingsError = $t('aiChat.settingsLoadFailed');
        } finally {
            settingsLoading = false;
        }
        loadMemory();
        loadPersona();
    }

    function closeSettings() {
        settingsOpen = false;
    }

    // switch to the new provider's default model so the select does not keep the previous provider's value
    function onProviderChange() {
        settingsDraft.default_model = settingsDraft.providers?.[settingsDraft.default_provider]?.default_model ?? '';
    }

    async function saveSettingsRequest() {
        const res = await fetch(`${API_BASE}/settings`, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({
                enabled: !!settingsDraft.enabled,
                rate_per_minute: Number(settingsDraft.rate_per_minute),
                daily_cost_cap: Number(settingsDraft.daily_cost_cap),
                currency: settingsDraft.currency,
                usd_to_idr_rate: Number(settingsDraft.usd_to_idr_rate),
                default_provider: settingsDraft.default_provider,
                default_model: settingsDraft.default_model,
                system_message: settingsDraft.system_message,
            }),
        });
        const data = await res.json().catch(() => null);
        if (!res.ok) throw new Error(data?.message || $t('aiChat.requestFailed', { status: res.status }));
        settingsData = data;
        usagePrefs = { currency: data.currency, usd_to_idr_rate: data.usd_to_idr_rate };
    }

    async function saveMemoryRequest() {
        const res = await fetch(`${API_BASE}/memory`, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ content: memoryDraft }),
        });
        const data = await res.json();
        memoryContent = data.content ?? memoryDraft;
        memoryDraft = memoryContent;
    }

    async function savePersonaRequest() {
        const res = await fetch(`${API_BASE}/persona`, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ content: personaDraft }),
        });
        const data = await res.json();
        personaContent = data.content ?? personaDraft;
        personaDraft = personaContent;
    }

    async function saveSettings() {
        if (settingsSaving || !settingsDraft) return;
        settingsSaving = true;
        settingsError = '';
        try {
            const tasks = [saveSettingsRequest()];
            if (memoryDirty) tasks.push(saveMemoryRequest());
            if (personaDirty) tasks.push(savePersonaRequest());
            await Promise.all(tasks);
            settingsOpen = false;
            ctx.ui?.toast?.($t('aiChat.settingsSaved'));
        } catch (error) {
            settingsError = error.message || $t('aiChat.settingsSaveFailed');
        } finally {
            settingsSaving = false;
        }
    }

    onMount(() => {
        if (inputEl) singleLineHeight = inputEl.scrollHeight;
        resumePendingTurns();

        // restore: jump to the last message after a remount
        tick().then(scrollToBottom);

        import('marked')
            .then((mod) => {
                // its own instance: the shared `marked` singleton belongs to every package, and this panel must never load off-site images
                marked = new mod.Marked({ gfm: true, breaks: true, renderer: safeRenderer(mod, { remoteImages: false }) });
                markedReady = true;
                // rendered markdown makes messages taller; rescroll unless the user scrolled up themselves
                if (!hasUserScrolled) tick().then(scrollToBottom);
            })
            .catch(() => {});



        fetch(`${API_BASE}/commands`)
            .then((res) => res.json())
            .then((data) => {
                if (Array.isArray(data.commands)) commands = data.commands;
            })
            .catch(() => {});

        fetch(`${API_BASE}/settings`)
            .then((res) => res.json())
            .then((data) => {
                if (data.currency) usagePrefs = { currency: data.currency, usd_to_idr_rate: data.usd_to_idr_rate };
            })
            .catch(() => {});
    });

    $: sessions = embedded ? $chatState.sessions.filter((s) => scopeKey(s.scope) === scopeKey(scope)) : $chatState.sessions;
    $: activeSession = $chatState.sessions.find((s) => s.id === activeId) ?? null;
    $: waiting = sending || !!activeSession?.pendingTurn;

    // a chat keeps the provider it started with, so its model menu comes from that provider
    // a value no session id can equal, so the first pass always loads
    let modelsFor = {};
    $: if (activeId !== modelsFor) loadModels(activeId);
    function loadModels(id) {
        modelsFor = id;
        fetch(`${API_BASE}/models${id ? `?session=${encodeURIComponent(id)}` : ''}`)
            .then((res) => res.json())
            .then((data) => {
                if (modelsFor !== id) return;
                if (Array.isArray(data.models)) models = data.models;
                if (typeof data.default_model === 'string') defaultModel = data.default_model;
                if (data.efforts?.length) efforts = data.efforts;
            })
            .catch(() => {});
    }
    // a stored pick the platform no longer offers falls back to its default
    // before /models answers (or when it is empty) the stored pick is sent as is and the server decides
    $: effectiveModel = models.length === 0 ? $chatState.model : models.some((m) => m.id === $chatState.model) ? $chatState.model : defaultModel || null;
    $: selectedModelInfo = models.find((m) => m.id === effectiveModel) ?? null;
    $: modelEfforts = selectedModelInfo?.efforts?.length ? selectedModelInfo.efforts : efforts;
    // an effort picked under another model is not sent to one that lacks it
    $: effectiveEffort = modelEfforts.includes($chatState.effort) ? $chatState.effort : modelEfforts.includes(DEFAULT_EFFORT) ? DEFAULT_EFFORT : (modelEfforts[0] ?? null);
    $: effortLabels = {
        low: $t('aiChat.effort.low'),
        medium: $t('aiChat.effort.medium'),
        high: $t('aiChat.effort.high'),
        xhigh: $t('aiChat.effort.xhigh'),
        max: $t('aiChat.effort.max'),
    };
    $: selectedEffortLabel = effortLabels[effectiveEffort] ?? effectiveEffort;
    // the menu stays open while the draft is exactly "/" + a command name; a space means the command is chosen
    $: commandMatch = /^\/([a-zA-Z0-9_-]*)$/.exec(draft);
    $: commandQuery = commandMatch ? commandMatch[1].toLowerCase() : null;
    $: filteredCommands =
        commandQuery === null ? [] : commands.filter((c) => c.name.toLowerCase().includes(commandQuery)).slice(0, 8);
    $: showCommandMenu = focused && commandQuery !== null && filteredCommands.length > 0 && !commandMenuDismissed;
    // render the body while focused or when the active session has messages, so history stays visible (ambient) after blur
    $: hasBody = focused || (activeSession && activeSession.messages.length > 0);

    function scrollToBottom() {
        if (bodyEl) bodyEl.scrollTop = bodyEl.scrollHeight;
    }

    // more than 40px from the bottom counts as reading upward
    function onBodyScroll() {
        if (!bodyEl) return;
        hasUserScrolled = bodyEl.scrollHeight - bodyEl.scrollTop - bodyEl.clientHeight > 40;
    }

    function ensureSession() {
        if (!activeSession) createSession(myScope);
    }

    async function handleFocusIn() {
        // focusin bubbles on every focus move inside the panel; reset the view only on the blur->focus transition,
        // otherwise clicking a History button removes it from the DOM before its click runs
        if (!focused) {
            view = 'chat';
        }
        focused = true;
        ensureSession();
        await tick();
        scrollToBottom();
    }

    function handleFocusOut() {
        // focus may not have settled at focusout in some browsers; check activeElement a frame later
        requestAnimationFrame(() => {
            if (rootEl && !rootEl.contains(document.activeElement)) {
                modelMenuOpen = false;
                commandMenuDismissed = true;
                // an embed stays open; only its menus close
                if (embedded) return;
                focused = false;
                // an ambient panel always shows chat, never a faded History view
                view = 'chat';
            }
        });
    }

    function focusInputIfBackground(event) {
        // a click on empty panel space focuses the input
        if (event.target === event.currentTarget) inputEl?.focus();
    }

    // measure scrollHeight at height:auto (reflow, no paint), restore the old height, then set the target in the next rAF
    // so the CSS height transition animates old -> new
    function autoGrow() {
        if (!inputEl) return;
        inputEl.style.height = 'auto';
        const next = inputEl.scrollHeight;
        inputEl.style.height = lastInputHeight != null ? `${lastInputHeight}px` : `${next}px`;
        requestAnimationFrame(() => {
            if (inputEl) inputEl.style.height = `${next}px`;
        });
        lastInputHeight = next;
        isMultiline = singleLineHeight > 0 && next > singleLineHeight + 2;
        commandActiveIndex = 0;
        commandMenuDismissed = false;
    }

    async function pickCommand(cmd) {
        draft = `/${cmd.name} `;
        commandMenuDismissed = false;
        await tick();
        autoGrow();
        if (inputEl) {
            const end = inputEl.value.length;
            inputEl.setSelectionRange(end, end);
            inputEl.focus();
        }
    }

    async function send() {
        const text = draft.trim();
        if (!text || waiting) return;
        ensureSession();
        const current = get(chatState);
        const sessionId = activeSessionIdFor(current, myScope);
        // a scoped chat keeps its scope wherever it is continued, also from the overlay's history
        const sessionScope = current.sessions.find((s) => s.id === sessionId)?.scope ?? null;
        appendMessage(sessionId, { role: 'user', text, time: Date.now() });
        draft = '';
        sending = true;
        isMultiline = false;
        await tick();
        if (inputEl) inputEl.style.height = 'auto';
        scrollToBottom();

        let handedOff = false;
        try {
            const res = await fetch(`${API_BASE}/${sessionId}/message`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({
                    text,
                    model: effectiveModel,
                    effort: effectiveEffort,
                    scope: sessionScope
                        ? { provider: sessionScope.provider, ref: sessionScope.ref, focus: embedded && scopeKey(sessionScope) === scopeKey(scope) ? focus : null }
                        : null,
                }),
            });
            const data = await res.json().catch(() => null);
            if (!res.ok) {
                throw new Error(data?.message || $t('aiChat.requestFailed', { status: res.status }));
            }
            if (res.status === 202 && data?.turn_id) {
                // the reply is written by aichatd after this request; a reload resumes the wait (resumePendingTurns)
                setPendingTurn(sessionId, data.turn_id);
                handedOff = true;
                sending = false;
                await awaitTurn(sessionId, data.turn_id);
                return;
            }
            if (data.peer_data && !embedded) loadPeerReview();
            appendMessage(sessionId, {
                role: 'ai',
                text: data.reply || $t('aiChat.emptyReply'),
                time: Date.now(),
                usage: data.usage ?? null,
                costUsd: typeof data.cost_usd === 'number' ? data.cost_usd : null,
            });
        } catch (error) {
            appendMessage(sessionId, {
                role: 'ai',
                text: `⚠️ ${error.message || $t('aiChat.connectFailed')}`,
                time: Date.now(),
            });
        } finally {
            sending = false;
            if (!handedOff) {
                await tick();
                scrollToBottom();
                if (embedded) onTurnEnd?.();
                else window.dispatchEvent(new CustomEvent('dlabsos:assistant-turn-end'));
            }
        }
    }

    async function awaitTurn(sessionId, turnId) {
        const out = await followTurn(API_BASE, sessionId, turnId);
        const message =
            out.status === 'done'
                ? { role: 'ai', text: out.reply || $t('aiChat.emptyReply'), time: Date.now(), usage: out.usage ?? null, costUsd: typeof out.cost_usd === 'number' ? out.cost_usd : null }
                : { role: 'ai', text: `⚠️ ${out.message || $t('aiChat.turnLost')}`, time: Date.now() };
        if (!completeTurn(sessionId, turnId, message)) return;
        if (out.peer_data && !embedded) loadPeerReview();
        await tick();
        scrollToBottom();
        if (embedded) onTurnEnd?.();
        else window.dispatchEvent(new CustomEvent('dlabsos:assistant-turn-end'));
    }

    // turns still running when the page was left are followed again; completeTurn keeps two panels from adding the answer twice
    function resumePendingTurns() {
        for (const session of get(chatState).sessions) {
            if (session.pendingTurn) awaitTurn(session.id, session.pendingTurn);
        }
    }

    // the slash-command menu goes first via `before`: Arrow/Enter/Tab/Escape pick a command instead of sending
    function commandMenuKeydown(event) {
        if (!showCommandMenu) return false;
        if (event.key === 'ArrowDown') {
            event.preventDefault();
            commandActiveIndex = (commandActiveIndex + 1) % filteredCommands.length;
            return true;
        }
        if (event.key === 'ArrowUp') {
            event.preventDefault();
            commandActiveIndex = (commandActiveIndex - 1 + filteredCommands.length) % filteredCommands.length;
            return true;
        }
        if (event.key === 'Enter' || event.key === 'Tab') {
            event.preventDefault();
            pickCommand(filteredCommands[commandActiveIndex]);
            return true;
        }
        if (event.key === 'Escape') {
            event.preventDefault();
            commandMenuDismissed = true;
            return true;
        }
        return false;
    }
    const handleKeydown = composerKeydown({ send, before: commandMenuKeydown });

    async function startNewSession() {
        createSession(myScope);
        view = 'chat';
        focused = true;
        draft = '';
        await tick();
        inputEl?.focus();
    }

    function openHistory() {
        view = 'history';
        focused = true;
    }

    async function loadMemory() {
        memoryLoading = true;
        try {
            const res = await fetch(`${API_BASE}/memory`);
            const data = await res.json();
            memoryContent = data.content ?? '';
            memoryDraft = memoryContent;
        } catch {
            // keep the draft as is when the fetch fails
        } finally {
            memoryLoading = false;
        }
    }

    async function loadPersona() {
        personaLoading = true;
        try {
            const res = await fetch(`${API_BASE}/persona`);
            const data = await res.json();
            personaContent = data.content ?? '';
            personaDraft = personaContent;
        } catch {
            // keep the draft as is when the fetch fails
        } finally {
            personaLoading = false;
        }
    }

    async function pickSession(id) {
        selectSession(id, myScope);
        view = 'chat';
        await tick();
        scrollToBottom();
        inputEl?.focus();
    }

    function removeSession(id, event) {
        event.stopPropagation();
        deleteSession(id);
    }

    async function clearAllSessions() {
        const ok = await confirm({
            message: $t('aiChat.confirmClear', { count: sessions.length }),
            confirmLabel: $t('aiChat.clearAll'),
        });
        if (!ok) return;
        clearSessions(myScope);
    }

    function toggleModelMenu() {
        modelMenuOpen = !modelMenuOpen;
        modelMenuView = 'main';
    }

    // switching the {#if modelMenuView}/{#if modelMenuOpen} branch removes the clicked button, focus falls to <body>
    // and handleFocusOut would collapse the panel; refocus the always-present trigger instead
    async function refocusTrigger() {
        await tick();
        modelTriggerEl?.focus();
    }

    function pickModel(id) {
        setModel(id);
        modelMenuOpen = false;
        refocusTrigger();
    }

    function pickEffort(id) {
        setEffort(id);
        modelMenuView = 'main';
        modelMenuOpen = false;
        refocusTrigger();
    }

    function openEffortView() {
        modelMenuView = 'effort';
        refocusTrigger();
    }

    function backToMainView() {
        modelMenuView = 'main';
        refocusTrigger();
    }

    function relativeTime(ts) {
        const diffMin = Math.round((Date.now() - ts) / 60_000);
        if (diffMin < 1) return $t('aiChat.time.now');
        if (diffMin < 60) return $t('aiChat.time.minutes', { count: diffMin });
        const diffHour = Math.round(diffMin / 60);
        if (diffHour < 24) return $t('aiChat.time.hours', { count: diffHour });
        return $t('aiChat.time.days', { count: Math.round(diffHour / 24) });
    }
</script>

<div class="ai-chat" class:is-embedded={embedded} bind:this={rootEl} on:focusin={handleFocusIn} on:focusout={handleFocusOut}>
    <div class="ai-panel" class:is-ambient={!focused}>
        {#if hasBody}
            {#if view === 'chat'}
                {#if activeSession && (activeSession.messages.length > 0 || waiting)}
                    <div class="ai-body" bind:this={bodyEl} on:scroll={onBodyScroll} on:click={focusInputIfBackground}>
                        {#each activeSession.messages as msg (msg.time)}
                            {#if msg.role === 'ai'}
                                {@const ctx = extractContextChart(msg.text)}
                                <div class="ai-msg ai ai-msg-markdown" in:fly={{ y: 8, duration: 220, easing: cubicOut }}>
                                    {#if ctx}
                                        {@html renderMarkdown(ctx.before, markedReady)}
                                        <ContextUsageChart data={ctx.data} />
                                        {@html renderMarkdown(ctx.after, markedReady)}
                                    {:else}
                                        {@html renderMarkdown(msg.text, markedReady)}
                                    {/if}
                                </div>
                                {#if msg.usage}
                                    <div class="ai-msg-meta" aria-label={$t('aiChat.usage.aria')}>
                                        <span title={$t('aiChat.usage.in')}>↑{formatTokens(msg.usage.input_tokens)}</span>
                                        <span title={$t('aiChat.usage.out')}>↓{formatTokens(msg.usage.output_tokens)}</span>
                                        {#if msg.costUsd}<span title={$t('aiChat.usage.cost')}>{formatCost(msg.costUsd)}</span>{/if}
                                    </div>
                                {/if}
                            {:else}
                                <div class="ai-msg {msg.role}" in:fly={{ y: 8, duration: 220, easing: cubicOut }}>{msg.text}</div>
                            {/if}
                        {/each}
                        {#if waiting}
                            <div class="ai-msg ai is-typing" aria-label={$t('aiChat.typing')} in:fly={{ y: 8, duration: 220, easing: cubicOut }}>
                                <span></span><span></span><span></span>
                            </div>
                        {/if}
                    </div>
                {/if}
            {:else}
                <div class="ai-body" on:click={focusInputIfBackground}>
                    {#if sessions.length === 0}
                        <div class="ai-empty"><EmptyState compact>{$t('aiChat.history.empty')}</EmptyState></div>
                    {:else}
                        <div class="ai-history-header">
                            <span class="ai-history-count">{$t('aiChat.history.count', { count: sessions.length })}</span>
                            <button type="button" class="ai-history-clear" on:click={clearAllSessions}>{$t('aiChat.clearAll')}</button>
                        </div>
                        {#each sessions as s (s.id)}
                            <button
                                type="button"
                                class="ai-history-row"
                                class:is-active={s.id === activeId}
                                on:click={() => pickSession(s.id)}
                            >
                                <span class="ai-history-dot" class:active={s.id === activeId}></span>
                                <span class="ai-history-text">
                                    <span class="ai-history-title">{s.title || $t('aiChat.newChat')}{#if !embedded && s.scope?.label}<span class="ai-model-tag">{s.scope.label}</span>{/if}</span>
                                    <span class="ai-history-preview">{s.messages[s.messages.length - 1]?.text ?? $t('aiChat.noMessages')}</span>
                                </span>
                                <span class="ai-history-time">{relativeTime(s.updatedAt)}</span>
                                <span
                                    class="ai-history-remove"
                                    role="button"
                                    tabindex="0"
                                    on:click={(e) => removeSession(s.id, e)}
                                    on:keydown={(e) => e.key === 'Enter' && removeSession(s.id, e)}
                                    aria-label={$t('aiChat.removeSession')}
                                >✕</span>
                            </button>
                        {/each}
                    {/if}
                </div>
            {/if}
        {/if}

        <div class="ai-footer">
            {#if showCommandMenu}
                <div class="ai-command-menu">
                    {#each filteredCommands as cmd, i (cmd.source + '/' + cmd.name)}
                        <button
                            type="button"
                            class="ai-command-option"
                            class:is-active={i === commandActiveIndex}
                            on:click={() => pickCommand(cmd)}
                            on:mouseenter={() => (commandActiveIndex = i)}
                        >
                            <span class="ai-command-option-text">
                                <span class="ai-command-option-name">/{cmd.name}</span>
                                <span class="ai-command-option-desc">{cmd.desc}</span>
                            </span>
                            <span class="ai-model-tag">{cmd.source}</span>
                        </button>
                    {/each}
                </div>
            {/if}
            <div class="ai-input-row" class:is-multiline={isMultiline}>
                <span class="ai-avatar"><ClaudeLogo size="1rem" /></span>
                <textarea
                    rows="1"
                    placeholder={activeSession && activeSession.messages.length > 0 ? $t('aiChat.input.ongoing') : $t('aiChat.input.empty')}
                    bind:value={draft}
                    bind:this={inputEl}
                    on:keydown={handleKeydown}
                    on:input={autoGrow}
                ></textarea>
            </div>
            {#each hasBody ? peerReview : [] as item (item.id)}
                <Alert variant="warn" title={$t('aiChat.peerReviewTitle', { file: item.file })}>
                    <p>{$t('aiChat.peerReviewBody')}</p>
                    <CodeBlock code={item.proposed} language="markdown" />
                    <Button size="sm" variant="primary" on:click={() => decidePeerReview(item.id, 'accept')}>{$t('aiChat.peerReviewAccept')}</Button>
                    <Button size="sm" variant="ghost" on:click={() => decidePeerReview(item.id, 'discard')}>{$t('aiChat.peerReviewDiscard')}</Button>
                </Alert>
            {/each}
            {#if hasBody}
                <div class="ai-footer-actions">
                    <div class="ai-footer-left">
                        <button type="button" class="ai-footer-btn" class:is-active={view === 'history'} on:click={openHistory}><Icon name="history" size={14} strokeWidth={1.9} /> {$t('aiChat.history')}</button>
                        <Button variant="ghost" size="sm" icon="plus" on:click={startNewSession}>{$t('aiChat.newChat')}</Button>
                        {#if !embedded}
                            <Button variant="ghost" size="sm" icon="settings" on:click={openSettings}>{$t('aiChat.settings')}</Button>
                        {/if}
                        {#if $pending.enabled}
                            <Button variant="ghost" size="sm" icon="bot" on:click={() => openAgents()}>
                                {$t('aiChat.agents')}
                                {#if $pending.count}<Badge variant="accent">{$pending.count}</Badge>{/if}
                            </Button>
                        {/if}
                    </div>

                    <div class="ai-model-select">
                        <button type="button" class="ai-model-trigger" bind:this={modelTriggerEl} on:click={toggleModelMenu} aria-expanded={modelMenuOpen}>
                            <span class="ai-model-name">{selectedModelInfo?.name ?? effectiveModel ?? $t('aiChat.default')}</span>
                            <span class="ai-model-effort">{selectedEffortLabel}</span>
                            <span class="ai-model-chevron" class:is-open={modelMenuOpen}><Icon name="chevron-down" size={13} strokeWidth={2} /></span>
                        </button>

                        {#if modelMenuOpen}
                            <div class="ai-model-menu">
                                {#if modelMenuView === 'main'}
                                    {#each models as m (m.id)}
                                        <button type="button" class="ai-model-option" on:click={() => pickModel(m.id)}>
                                            <span class="ai-model-option-text">
                                                <span class="ai-model-option-inline">
                                                    <span class="ai-model-option-name">{m.name}</span>
                                                    {#if m.id === defaultModel}
                                                        <span class="ai-model-tag">{$t('aiChat.default')}</span>
                                                    {/if}
                                                </span>
                                                <span class="ai-model-option-desc">{m.desc}</span>
                                            </span>
                                            {#if m.id === effectiveModel}
                                                <span class="ai-model-check">✓</span>
                                            {/if}
                                        </button>
                                    {/each}
                                    <div class="ai-model-divider"></div>
                                    <button type="button" class="ai-model-row" on:click={openEffortView}>
                                        <span>{$t('aiChat.effort')}</span>
                                        <span class="ai-model-row-value">{selectedEffortLabel} ›</span>
                                    </button>
                                {:else}
                                    <button type="button" class="ai-model-row ai-model-back" on:click={backToMainView}>‹ {$t('aiChat.effort')}</button>
                                    <p class="ai-model-desc">{$t('aiChat.effortDesc')}</p>
                                    {#each modelEfforts as e (e)}
                                        <button type="button" class="ai-model-option" on:click={() => pickEffort(e)}>
                                            <span class="ai-model-option-inline">
                                                <span class="ai-model-option-name">{effortLabels[e] ?? e}</span>
                                                {#if e === DEFAULT_EFFORT}
                                                    <span class="ai-model-tag">{$t('aiChat.default')}</span>
                                                {/if}
                                            </span>
                                            {#if e === effectiveEffort}
                                                <span class="ai-model-check">✓</span>
                                            {/if}
                                        </button>
                                    {/each}
                                {/if}
                            </div>
                        {/if}
                    </div>
                </div>
            {/if}
        </div>
    </div>
</div>

{#if settingsOpen}
    <Modal bare shadow={false} label={$t('aiChat.settings.title')} zIndex={2100} on:backdrop={closeSettings}>
        <!-- own form so Enter in any field saves; one form because everything saves through one action -->
        <form class="ai-settings" on:submit|preventDefault={saveSettings}>
            <div class="ai-settings-header">
                <h2>{$t('aiChat.settings.title')}</h2>
                <Button type="button" variant="ghost" size="sm" on:click={closeSettings} aria-label={$t('aiChat.close')}>✕</Button>
            </div>

            {#if settingsLoading}
                <p class="ai-settings-hint ai-settings-fallback">{$t('aiChat.loading')}</p>
            {:else if settingsDraft}
                <div class="ai-settings-body">
                    <h3 class="ai-settings-group-title">{$t('aiChat.group.connection')}</h3>
                    <SettingsList>
                        <Row icon="power" title={$t('aiChat.enable')}>
                            <svelte:fragment slot="badges">
                                <InfoTooltip text={$t('aiChat.enableTip')} />
                            </svelte:fragment>
                            <svelte:fragment slot="trailing">
                                <Toggle bind:checked={settingsDraft.enabled} />
                            </svelte:fragment>
                        </Row>
                        <Row icon="terminal" title="Claude Code CLI" description={settingsData?.connection?.claude_cli || $t('aiChat.cliMissing')}>
                            <svelte:fragment slot="trailing">
                                <Badge variant={settingsData?.connection?.claude_detected ? 'success' : 'warn'}>
                                    {settingsData?.connection?.claude_detected ? $t('aiChat.detected') : $t('aiChat.absent')}
                                </Badge>
                            </svelte:fragment>
                        </Row>
                        <Row icon="activity" title={$t('aiChat.daemonTitle')} description={settingsData?.connection?.daemon_running ? $t('aiChat.daemonRunning', { sessions: settingsData.connection.active_sessions, auth: settingsData.connection.auth || '-' }) : $t('aiChat.daemonDown')}>
                            <svelte:fragment slot="trailing">
                                <Badge variant={settingsData?.connection?.daemon_running ? 'success' : 'warn'}>
                                    {settingsData?.connection?.daemon_running ? $t('aiChat.connected') : $t('aiChat.stopped')}
                                </Badge>
                            </svelte:fragment>
                        </Row>
                    </SettingsList>

                    {#if settingsData && Number(settingsDraft.daily_cost_cap) > 0}
                        <Field label={$t('aiChat.spentToday')}>
                            <span class="ai-usage-value" slot="label-end">
                                {formatCost(settingsData.spent_today, settingsDraft)} / {formatCost(settingsDraft.daily_cost_cap, settingsDraft)}
                            </span>
                            <div class="ai-usage-meter">
                                <Meter value={settingsData.spent_today} max={Math.max(Number(settingsDraft.daily_cost_cap), 0.01)} />
                            </div>
                        </Field>
                    {/if}

                    <h3 class="ai-settings-group-title">{$t('aiChat.group.provider')}</h3>
                    <SettingsList>
                        <Row icon="bot" title={$t('aiChat.provider')}>
                            <svelte:fragment slot="badges">
                                <InfoTooltip text={$t('aiChat.providerTip')} />
                            </svelte:fragment>
                            <svelte:fragment slot="trailing">
                                <Select
                                    size="sm"
                                    options={providerOptions}
                                    bind:value={settingsDraft.default_provider}
                                    on:change={onProviderChange}
                                />
                            </svelte:fragment>
                        </Row>
                        <Row icon="bot" title={$t('aiChat.defaultModel')}>
                            <svelte:fragment slot="badges">
                                <InfoTooltip text={$t('aiChat.defaultModelTip')} />
                            </svelte:fragment>
                            <svelte:fragment slot="trailing">
                                {#if modelOptions.length}
                                    <Select size="sm" options={modelOptions} bind:value={settingsDraft.default_model} />
                                {:else}
                                    <Input size="sm" placeholder={$t('aiChat.modelPlaceholder')} bind:value={settingsDraft.default_model} />
                                {/if}
                            </svelte:fragment>
                        </Row>
                    </SettingsList>

                    <Field label={$t('aiChat.extra')}>
                        <svelte:fragment slot="label-end">
                            <InfoTooltip text={$t('aiChat.extraTip')} />
                        </svelte:fragment>
                        <Textarea rows={3} placeholder={$t('aiChat.extraPlaceholder')} bind:value={settingsDraft.system_message} />
                    </Field>

                    <Field label={$t('aiChat.memory')} hint={memoryDirty ? $t('aiChat.unsaved') : ''}>
                        <svelte:fragment slot="label-end">
                            <InfoTooltip text={$t('aiChat.memoryTip')} />
                        </svelte:fragment>
                        <Textarea
                            rows={6}
                            bind:value={memoryDraft}
                            placeholder={memoryLoading ? $t('aiChat.loading') : $t('aiChat.memoryEmpty')}
                            disabled={memoryLoading}
                        />
                    </Field>

                    <Field label={$t('aiChat.persona')} hint={personaDirty ? $t('aiChat.unsaved') : ''}>
                        <svelte:fragment slot="label-end">
                            <InfoTooltip text={$t('aiChat.personaTip')} />
                        </svelte:fragment>
                        <Textarea
                            rows={6}
                            bind:value={personaDraft}
                            placeholder={personaLoading ? $t('aiChat.loading') : $t('aiChat.personaEmpty')}
                            disabled={personaLoading}
                        />
                    </Field>

                    <h3 class="ai-settings-group-title">{$t('aiChat.group.cost')}</h3>
                    <SettingsList>
                        <Row icon="dollar-sign" title={$t('aiChat.currency')}>
                            <svelte:fragment slot="badges">
                                <InfoTooltip text={$t('aiChat.currencyTip')} />
                            </svelte:fragment>
                            <svelte:fragment slot="trailing">
                                <Select
                                    size="sm"
                                    options={[{ value: 'usd', label: 'USD ($)' }, { value: 'idr', label: 'IDR (Rp)' }]}
                                    bind:value={settingsDraft.currency}
                                />
                            </svelte:fragment>
                        </Row>
                        {#if settingsDraft.currency === 'idr'}
                            <Row icon="dollar-sign" title={$t('aiChat.rate')}>
                                <svelte:fragment slot="badges">
                                    <InfoTooltip text={$t('aiChat.rateTip')} />
                                </svelte:fragment>
                                <svelte:fragment slot="trailing">
                                    <Input size="sm" type="number" min="1" step="50" bind:value={settingsDraft.usd_to_idr_rate} />
                                </svelte:fragment>
                            </Row>
                        {/if}
                        <Row icon="dollar-sign" title={$t('aiChat.dailyCap')}>
                            <svelte:fragment slot="badges">
                                <InfoTooltip text={$t('aiChat.dailyCapTip')} />
                            </svelte:fragment>
                            <svelte:fragment slot="trailing">
                                <Input size="sm" type="number" min="0" step="0.5" bind:value={settingsDraft.daily_cost_cap} />
                            </svelte:fragment>
                        </Row>
                        <Row icon="gauge" title={$t('aiChat.rpm')}>
                            <svelte:fragment slot="badges">
                                <InfoTooltip text={$t('aiChat.rpmTip')} />
                            </svelte:fragment>
                            <svelte:fragment slot="trailing">
                                <Input size="sm" type="number" min="0" step="1" bind:value={settingsDraft.rate_per_minute} />
                            </svelte:fragment>
                        </Row>
                    </SettingsList>

                    {#if settingsError}
                        <p class="ai-settings-error">{settingsError}</p>
                    {/if}
                </div>

                <div class="ai-settings-footer">
                    <Button type="button" on:click={closeSettings}>{$t('aiChat.cancel')}</Button>
                    <Button type="submit" variant="primary" loading={settingsSaving}>{$t('aiChat.save')}</Button>
                </div>
            {:else}
                <p class="ai-settings-error ai-settings-fallback">{settingsError || $t('aiChat.settingsLoadFailed')}</p>
            {/if}
        </form>
    </Modal>
{/if}

<style>
    .ai-chat {
        width: 100%;
        height: 100%;
        display: flex;
        flex-direction: column;
        align-items: center;
        /* anchored to the slot bottom inside the fluid grid slot */
        justify-content: flex-end;
    }

    .ai-chat:not(.is-embedded) {
        --dlabsos-text-muted: color-mix(in srgb, var(--dlabsos-text) 82%, transparent);
    }

    .ai-avatar {
        flex-shrink: 0;
        width: 1.7rem;
        height: 1.7rem;
        border-radius: 50%;
        display: flex;
        align-items: center;
        justify-content: center;
        background: linear-gradient(135deg, var(--dlabsos-blue), var(--dlabsos-green));
        color: #fff;
        font-size: 0.82rem;
    }

    .ai-panel {
        /* fills the grid slot; sized by the resize handle in WidgetHost.svelte */
        width: 100%;
        max-height: 100%;
        display: flex;
        flex-direction: column;
        border-radius: 1.1rem;
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-liquid-tint);
        -webkit-backdrop-filter: var(--dlabsos-liquid-blur);
        backdrop-filter: var(--dlabsos-liquid-blur);
        box-shadow: var(--dlabsos-liquid-shine), var(--dlabsos-liquid-shadow);
        transition: background 0.28s ease, box-shadow 0.28s ease, border-color 0.28s ease, backdrop-filter 0.28s ease;
    }

    @media (prefers-reduced-transparency: reduce) {
        .ai-panel:not(.is-ambient) {
            background: var(--dlabsos-panel-bg-solid);
            -webkit-backdrop-filter: none;
            backdrop-filter: none;
        }
    }

    /* embedded: the host window paints the surface; the chat fills it with the input pinned to the bottom */
    .ai-chat.is-embedded {
        align-items: stretch;
        min-height: 0;
    }

    .ai-chat.is-embedded .ai-panel {
        flex: 1;
        min-height: 0;
        max-height: none;
        border: 0;
        border-radius: 0;
        background: transparent;
        box-shadow: none;
        backdrop-filter: none;
    }

    /* only the message list scrolls; the input stays at the bottom however long the chat gets */
    .ai-chat.is-embedded .ai-body {
        min-height: 0;
    }

    .ai-chat.is-embedded .ai-footer {
        flex: none;
        margin-top: auto;
    }

    .ai-chat.is-embedded .ai-footer-actions,
    .ai-chat.is-embedded .ai-footer-left {
        flex-wrap: wrap;
    }

    /* the model button wraps to the left edge of a narrow panel, so its menu opens rightward */
    .ai-chat.is-embedded .ai-model-menu {
        right: auto;
        left: 0;
        max-width: calc(100vw - 2rem);
    }

    /* unfocused: the panel card turns fully transparent; with an empty session only the input pill shows */
    .ai-panel.is-ambient {
        background: transparent;
        border-color: transparent;
        backdrop-filter: none;
        box-shadow: none;
    }

    .ai-body {
        flex: 1;
        overflow-y: auto;
        min-height: 8rem;
        /* top > message gap > bottom, for a clear spacing hierarchy */
        padding: 1.1rem 0.9rem 0.5rem;
        display: flex;
        flex-direction: column;
        gap: 0.6rem;
        transition: mask-image 0.28s ease, -webkit-mask-image 0.28s ease;
        /* height-capped by .ai-panel; scrollable but with the scrollbar visually hidden */
        scrollbar-width: none;
        -ms-overflow-style: none;
    }

    .ai-body::-webkit-scrollbar {
        display: none;
    }

    /* older messages fade out while ambient; only the newest stays readable */
    .ai-panel.is-ambient .ai-body {
        mask-image: linear-gradient(to top, black 20%, transparent 92%);
        -webkit-mask-image: linear-gradient(to top, black 20%, transparent 92%);
    }

    /* colors and font come from <EmptyState compact> */
    .ai-empty {
        margin: auto;
    }

    .ai-msg {
        max-width: 84%;
        padding: 0.5rem 0.75rem;
        border-radius: 1rem;
        font-size: 0.82rem;
        line-height: 1.45;
        overflow-wrap: break-word;
    }

    .ai-msg.ai {
        align-self: flex-start;
        background: var(--dlabsos-glass-bg);
        border: 1px solid var(--dlabsos-surface-border);
        box-shadow: var(--dlabsos-liquid-shine);
        color: var(--dlabsos-text);
        border-bottom-left-radius: 0.3rem;
    }

    .ai-chat.is-embedded .ai-msg.ai {
        background: var(--dlabsos-panel-bg-muted);
        border-color: var(--dlabsos-panel-border);
        box-shadow: none;
    }

    .ai-msg.user {
        align-self: flex-end;
        background: linear-gradient(135deg, var(--dlabsos-blue), #1c6fa0);
        color: #fff;
        border-bottom-right-radius: 0.3rem;
    }

    /* style marked's output with our design tokens */
    .ai-msg-markdown :global(p) {
        margin: 0 0 0.5em;
    }

    .ai-msg-markdown :global(p:last-child) {
        margin-bottom: 0;
    }

    .ai-msg-markdown :global(h1),
    .ai-msg-markdown :global(h2),
    .ai-msg-markdown :global(h3),
    .ai-msg-markdown :global(h4) {
        margin: 0.9em 0 0.4em;
        font-weight: 700;
        line-height: 1.3;
        color: var(--dlabsos-text);
    }

    .ai-msg-markdown :global(h1:first-child),
    .ai-msg-markdown :global(h2:first-child),
    .ai-msg-markdown :global(h3:first-child),
    .ai-msg-markdown :global(h4:first-child) {
        margin-top: 0;
    }

    .ai-msg-markdown :global(h1) { font-size: 1rem; }
    .ai-msg-markdown :global(h2) { font-size: 0.94rem; }
    .ai-msg-markdown :global(h3) { font-size: 0.88rem; }
    .ai-msg-markdown :global(h4) { font-size: 0.84rem; }

    .ai-msg-markdown :global(strong) { font-weight: 700; }
    .ai-msg-markdown :global(em) { font-style: italic; }

    .ai-msg-markdown :global(ul),
    .ai-msg-markdown :global(ol) {
        margin: 0 0 0.5em;
        padding-left: 1.2em;
    }

    .ai-msg-markdown :global(li) {
        margin: 0.15em 0;
    }

    .ai-msg-markdown :global(a) {
        color: var(--dlabsos-blue);
        text-decoration: underline;
    }

    .ai-msg-markdown :global(code) {
        font-family: var(--font-mono);
        font-size: 0.78rem;
        background: rgb(var(--dlabsos-blue-rgb) / 0.1);
        padding: 0.1em 0.35em;
        border-radius: 0.3rem;
    }

    .ai-msg-markdown :global(pre) {
        margin: 0 0 0.5em;
        padding: 0.6em 0.75em;
        border-radius: 0.6rem;
        background: var(--dlabsos-panel-bg-muted);
        border: 1px solid var(--dlabsos-panel-border);
        white-space: pre-wrap;
        overflow-wrap: break-word;
    }

    .ai-msg-markdown :global(pre code) {
        background: none;
        padding: 0;
        font-size: 0.75rem;
        line-height: 1.5;
    }

    .ai-msg-markdown :global(hr) {
        margin: 0.6em 0;
        border: none;
        border-top: 1px solid var(--dlabsos-panel-border);
    }

    .ai-msg-markdown :global(blockquote) {
        margin: 0 0 0.5em;
        padding-left: 0.7em;
        border-left: 2px solid var(--dlabsos-panel-border);
        color: var(--dlabsos-text-muted);
    }

    .ai-msg-markdown :global(table) {
        width: 100%;
        table-layout: fixed;
        margin: 0 0 0.5em;
        border-collapse: collapse;
        /* th/td carry their own 4-side borders; neutralise the :where(table) baseline so the outer edge is not 2px */
        border: none;
        font-size: 0.74rem;
    }

    .ai-msg-markdown :global(th),
    .ai-msg-markdown :global(td) {
        padding: 0.35em 0.5em;
        border: 1px solid var(--dlabsos-panel-border);
        text-align: left;
        overflow-wrap: break-word;
    }

    .ai-msg-markdown :global(th) {
        font-weight: 700;
        background: var(--dlabsos-panel-bg-muted);
    }

    .ai-msg.is-typing {
        display: flex;
        gap: 0.3rem;
        align-items: center;
        padding: 0.65rem 0.85rem;
    }

    .ai-msg.is-typing span {
        width: 0.4rem;
        height: 0.4rem;
        border-radius: 50%;
        background: var(--dlabsos-text-muted);
        animation: ai-typing-bounce 1s infinite ease-in-out;
    }

    .ai-msg.is-typing span:nth-child(2) { animation-delay: 0.15s; }
    .ai-msg.is-typing span:nth-child(3) { animation-delay: 0.3s; }

    @keyframes ai-typing-bounce {
        0%, 60%, 100% { transform: translateY(0); opacity: 0.5; }
        30% { transform: translateY(-3px); opacity: 1; }
    }

    @media (prefers-reduced-motion: reduce) {
        .ai-msg.is-typing span { animation: none; }
    }

    /* per-message usage line under the AI bubble, left-aligned with it */
    .ai-msg-meta {
        align-self: flex-start;
        display: flex;
        align-items: center;
        gap: 0.5rem;
        margin-top: -0.35rem;
        padding: 0 0.75rem;
        font-size: 0.62rem;
        font-family: var(--font-mono);
        color: var(--dlabsos-text-muted);
        opacity: 0.7;
    }

    .ai-footer {
        position: relative;
        padding: 0.5rem 0.6rem 0.6rem;
    }

    .ai-command-menu {
        position: absolute;
        bottom: calc(100% + 0.4rem);
        left: 0.6rem;
        right: 0.6rem;
        max-height: 16rem;
        overflow-y: auto;
        display: flex;
        flex-direction: column;
        padding: 0.4rem;
        border-radius: 0.85rem;
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-material-menu-bg);
        -webkit-backdrop-filter: var(--dlabsos-material-menu-filter);
        backdrop-filter: var(--dlabsos-material-menu-filter);
        box-shadow: var(--dlabsos-liquid-shine), var(--dlabsos-shadow-md);
        animation: ai-panel-in 140ms cubic-bezier(0.16, 1, 0.3, 1);
    }

    @media (prefers-reduced-transparency: reduce) {
        .ai-command-menu {
            background: var(--dlabsos-panel-bg-solid);
            -webkit-backdrop-filter: none;
            backdrop-filter: none;
        }
    }

    .ai-command-option {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 0.6rem;
        text-align: left;
        border: none;
        background: transparent;
        padding: 0.5rem 0.6rem;
        border-radius: 0.55rem;
        cursor: pointer;
        font-family: inherit;
        color: inherit;
    }

    .ai-command-option:hover,
    .ai-command-option.is-active {
        background: var(--dlabsos-panel-bg-muted);
    }

    .ai-command-option-text {
        display: flex;
        flex-direction: column;
        gap: 0.1rem;
        min-width: 0;
    }

    .ai-command-option-name {
        font-size: 0.8rem;
        font-weight: 600;
        color: var(--dlabsos-text);
        font-family: var(--font-mono);
    }

    .ai-command-option-desc {
        font-size: 0.68rem;
        color: var(--dlabsos-text-muted);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .ai-input-row {
        display: flex;
        /* single line: avatar and text centered */
        align-items: center;
        gap: 0.5rem;
        padding: 0.4rem 0.75rem 0.4rem 0.6rem;
        border-radius: 1.25rem;
        background: var(--dlabsos-liquid-tint);
        -webkit-backdrop-filter: var(--dlabsos-liquid-blur);
        backdrop-filter: var(--dlabsos-liquid-blur);
        border: 1px solid var(--dlabsos-surface-border);
        box-shadow: var(--dlabsos-liquid-shine), var(--dlabsos-glass-shadow);
        transition: background 0.2s ease, border-color 0.2s ease;
    }

    .ai-input-row:focus-within {
        background: var(--dlabsos-liquid-tint-hover);
    }

    .ai-chat.is-embedded .ai-input-row {
        background: var(--dlabsos-input-bg);
        -webkit-backdrop-filter: none;
        backdrop-filter: none;
        border-color: var(--dlabsos-panel-border);
        box-shadow: none;
    }

    /* multi-line: avatar sticks to the top, text grows downward */
    .ai-input-row.is-multiline {
        align-items: flex-start;
    }

    .ai-input-row textarea {
        flex: 1;
        resize: none;
        overflow-y: auto;
        /* cancel the native textarea min-height:4rem; this input auto-grows via JS */
        min-height: 0;
        max-height: 8rem;
        /* height is set imperatively by autoGrow(); the transition smooths growth/shrink */
        transition: height 0.16s ease-out;
        border: none;
        border-radius: 0;
        background: transparent;
        -webkit-backdrop-filter: none;
        backdrop-filter: none;
        outline: none;
        box-shadow: none;
        appearance: none;
        font-family: inherit;
        font-size: 0.82rem;
        line-height: 1.4;
        color: var(--dlabsos-text);
        padding: 0;
        /* hide the scrollbar (it flickers during the height transition); wheel scrolling still works */
        scrollbar-width: none; /* Firefox */
    }
    .ai-input-row textarea::-webkit-scrollbar { display: none; } /* WebKit/Chrome */

    .ai-input-row textarea:focus,
    .ai-input-row textarea:focus-visible {
        outline: none;
        background: transparent;
        border-color: transparent;
        box-shadow: none;
    }

    .ai-input-row textarea::placeholder {
        color: var(--dlabsos-text-muted);
    }

    .ai-footer-actions {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 0.4rem;
        margin-top: 0.55rem;
        opacity: 1;
        transition: opacity 0.28s ease;
    }

    .ai-footer-left {
        display: flex;
        align-items: center;
        gap: 0.4rem;
    }

    /* fades while ambient like .ai-body; only .ai-input-row stays */
    .ai-panel.is-ambient .ai-footer-actions {
        opacity: 0.72;
    }

    .ai-footer-btn {
        display: inline-flex;
        align-items: center;
        gap: 0.3rem;
        border: none;
        background: transparent;
        color: var(--dlabsos-text);
        font-size: 0.7rem;
        font-weight: 600;
        padding: 0.3rem 0.6rem;
        border-radius: 0.5rem;
        cursor: pointer;
        transition: background 0.15s ease, color 0.15s ease;
    }

    .ai-footer-btn:hover,
    .ai-footer-btn.is-active {
        background: rgb(var(--dlabsos-blue-rgb) / 0.12);
        color: var(--dlabsos-blue);
    }

    .ai-history-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 0.2rem 0.5rem 0.5rem;
    }

    .ai-history-count {
        font-size: 0.68rem;
        color: var(--dlabsos-text-muted);
    }

    .ai-history-clear {
        border: none;
        background: transparent;
        color: var(--dlabsos-text-muted);
        font-size: 0.68rem;
        font-weight: 600;
        padding: 0.2rem 0.4rem;
        border-radius: 0.4rem;
        cursor: pointer;
        transition: background 0.15s ease, color 0.15s ease;
    }

    .ai-history-clear:hover {
        background: rgb(var(--dlabsos-danger-rgb) / 0.12);
        color: var(--dlabsos-danger);
    }

    .ai-history-row {
        display: flex;
        align-items: center;
        gap: 0.6rem;
        padding: 0.55rem 0.5rem;
        border: none;
        background: transparent;
        border-radius: 0.6rem;
        width: 100%;
        text-align: left;
        font-family: inherit;
        color: inherit;
        cursor: pointer;
        transition: background 0.12s ease;
    }

    .ai-history-row:hover,
    .ai-history-row.is-active {
        background: var(--dlabsos-panel-bg-muted);
    }

    .ai-history-dot {
        flex-shrink: 0;
        width: 0.4rem;
        height: 0.4rem;
        border-radius: 50%;
        background: rgb(var(--dlabsos-blue-rgb) / 0.4);
    }

    .ai-history-dot.active {
        background: var(--dlabsos-green);
    }

    .ai-history-text {
        flex: 1;
        min-width: 0;
        display: flex;
        flex-direction: column;
    }

    .ai-history-title {
        font-size: 0.78rem;
        font-weight: 600;
        color: var(--dlabsos-text);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
    }

    .ai-history-preview {
        font-size: 0.68rem;
        color: var(--dlabsos-text-muted);
        white-space: nowrap;
        overflow: hidden;
        text-overflow: ellipsis;
        margin-top: 0.05rem;
    }

    .ai-history-time {
        flex-shrink: 0;
        font-family: var(--font-mono);
        font-size: 0.64rem;
        color: var(--dlabsos-text-muted);
    }

    .ai-history-remove {
        flex-shrink: 0;
        width: 1.3rem;
        height: 1.3rem;
        display: flex;
        align-items: center;
        justify-content: center;
        border-radius: 0.4rem;
        color: var(--dlabsos-text-muted);
        font-size: 0.68rem;
        cursor: pointer;
    }

    .ai-history-remove:hover {
        background: rgb(var(--dlabsos-danger-rgb) / 0.12);
        color: var(--dlabsos-danger);
    }

    .ai-model-select {
        position: relative;
        flex-shrink: 0;
    }

    .ai-model-trigger {
        display: flex;
        align-items: center;
        gap: 0.35rem;
        border: none;
        background: transparent;
        padding: 0.3rem 0.5rem;
        border-radius: 0.5rem;
        cursor: pointer;
        transition: background 0.15s ease;
    }

    .ai-model-trigger:hover {
        background: var(--dlabsos-panel-bg-muted);
    }

    .ai-model-name {
        font-size: 0.72rem;
        font-weight: 600;
        color: var(--dlabsos-text);
    }

    .ai-model-effort {
        font-size: 0.7rem;
        color: var(--dlabsos-text-muted);
    }

    .ai-model-chevron {
        display: inline-flex;
        color: var(--dlabsos-text-muted);
        transition: transform 0.15s ease;
    }

    .ai-model-chevron.is-open {
        transform: rotate(180deg);
    }

    .ai-model-menu {
        position: absolute;
        bottom: calc(100% + 0.5rem);
        right: 0;
        width: 16rem;
        max-height: 20rem;
        overflow-y: auto;
        display: flex;
        flex-direction: column;
        padding: 0.4rem;
        border-radius: 0.85rem;
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-material-menu-bg);
        -webkit-backdrop-filter: var(--dlabsos-material-menu-filter);
        backdrop-filter: var(--dlabsos-material-menu-filter);
        box-shadow: var(--dlabsos-liquid-shine), var(--dlabsos-shadow-md);
        animation: ai-panel-in 140ms cubic-bezier(0.16, 1, 0.3, 1);
    }

    @media (prefers-reduced-transparency: reduce) {
        .ai-command-menu {
            background: var(--dlabsos-panel-bg-solid);
            -webkit-backdrop-filter: none;
            backdrop-filter: none;
        }
    }

    .ai-model-option {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 0.5rem;
        text-align: left;
        border: none;
        background: transparent;
        padding: 0.5rem 0.6rem;
        border-radius: 0.55rem;
        cursor: pointer;
        font-family: inherit;
        color: inherit;
    }

    .ai-model-option:hover {
        background: var(--dlabsos-panel-bg-muted);
    }

    .ai-model-option-text {
        display: flex;
        flex-direction: column;
        gap: 0.1rem;
    }

    .ai-model-option-name {
        font-size: 0.8rem;
        font-weight: 600;
        color: var(--dlabsos-text);
    }

    .ai-model-option-desc {
        font-size: 0.68rem;
        color: var(--dlabsos-text-muted);
    }

    .ai-model-check {
        flex-shrink: 0;
        color: var(--dlabsos-blue);
        font-size: 0.8rem;
    }

    .ai-model-divider {
        height: 1px;
        margin: 0.35rem 0.2rem;
        background: var(--dlabsos-divider);
    }

    .ai-model-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        border: none;
        background: transparent;
        padding: 0.5rem 0.6rem;
        border-radius: 0.55rem;
        cursor: pointer;
        font-family: inherit;
        font-size: 0.78rem;
        font-weight: 600;
        color: var(--dlabsos-text);
    }

    .ai-model-row:hover {
        background: var(--dlabsos-panel-bg-muted);
    }

    .ai-model-row-value {
        font-size: 0.72rem;
        font-weight: 500;
        color: var(--dlabsos-text-muted);
    }

    .ai-model-back {
        color: var(--dlabsos-text-muted);
        margin-bottom: 0.2rem;
    }

    .ai-model-desc {
        margin: 0.15rem 0.6rem 0.5rem;
        font-size: 0.68rem;
        line-height: 1.45;
        color: var(--dlabsos-text-muted);
    }

    .ai-model-option-inline {
        display: flex;
        align-items: center;
        gap: 0.4rem;
    }

    .ai-model-tag {
        flex-shrink: 0;
        font-size: 0.6rem;
        font-weight: 600;
        color: var(--dlabsos-text);
        background: var(--dlabsos-fill-secondary);
        border: 1px solid var(--dlabsos-surface-border);
        padding: 0.1rem 0.4rem;
        border-radius: 0.35rem;
    }

    /* Modal runs `bare` so this panel owns the frame: header and footer must stay visible and only .ai-settings-body scrolls */
    .ai-settings {
        /* a <form>: zero the UA margin */
        margin: 0;
        width: min(34rem, calc(100vw - 2rem));
        /* below the 85vh cap of .dlabsos-modal (still active under `bare`) so the outer modal never scrolls on its own */
        max-height: 80vh;
        display: flex;
        flex-direction: column;
        border-radius: var(--dlabsos-radius-lg);
        border: 1px solid var(--dlabsos-panel-border);
        background: var(--dlabsos-panel-bg);
        box-shadow: var(--dlabsos-shadow-lg);
        overflow: hidden;
    }

    .ai-settings-header {
        flex-shrink: 0;
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: var(--dlabsos-space-3);
        padding: var(--dlabsos-space-5) var(--dlabsos-space-5) var(--dlabsos-space-4);
    }

    .ai-settings-fallback {
        padding: 0 var(--dlabsos-space-5) var(--dlabsos-space-5);
    }

    .ai-settings-header h2 {
        margin: 0;
        font-size: var(--dlabsos-fs-lg);
        font-weight: 700;
        color: var(--dlabsos-text);
    }

    /* small muted group title above each SettingsList; negative bottom margin pulls it against its group */
    .ai-settings-group-title {
        margin: 0 0 calc(var(--dlabsos-space-4) - var(--dlabsos-space-5));
        padding-left: var(--dlabsos-space-1);
        font-size: var(--dlabsos-fs-sm);
        font-weight: 600;
        color: var(--dlabsos-text-muted);
    }

    .ai-settings-body {
        /* flex-basis:auto, not flex:1 (0%): under an auto height capped by max-height, 0% starts at zero height and the form collapses */
        flex: 1 1 auto;
        min-height: 0;
        overflow-y: auto;
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-5);
        padding: 0 var(--dlabsos-space-5) var(--dlabsos-space-5);
    }

    /* SettingsList has overflow:hidden (min-height 0) and would shrink to ~2px; children must keep natural height so the body scrolls */
    .ai-settings-body > :global(*) {
        flex-shrink: 0;
    }

    .ai-settings-hint {
        margin: 0;
        font-size: var(--dlabsos-fs-md);
        color: var(--dlabsos-text-muted);
    }

    /* pushed to the right end of the label row, mono and muted */
    .ai-usage-value {
        margin-left: auto;
        font-family: var(--font-mono);
        font-size: var(--dlabsos-fs-sm);
        color: var(--dlabsos-text-muted);
    }

    /* blue-to-green like the metrics rail bars; unlayered, so it beats every Meter rule incl. .is-warn/.is-danger, scoped to this widget by the ancestor class */
    .ai-usage-meter :global(.dlabsos-meter-fill) {
        background: linear-gradient(90deg, var(--dlabsos-blue), var(--dlabsos-green));
    }

    .ai-settings-error {
        margin: 0;
        font-size: var(--dlabsos-fs-sm);
        color: var(--dlabsos-danger);
    }

    .ai-settings-footer {
        flex-shrink: 0;
        display: flex;
        align-items: center;
        justify-content: flex-end;
        gap: var(--dlabsos-space-3);
        padding: var(--dlabsos-space-4) var(--dlabsos-space-5) var(--dlabsos-space-5);
        border-top: 1px solid var(--dlabsos-panel-border);
    }
</style>
