<script>
    import { onMount, tick } from 'svelte';
    import { fly } from 'svelte/transition';
    import { cubicOut } from 'svelte/easing';
    import { appendMessage, chatState, createSession, deleteSession, clearSessions, selectSession, setEffort, setModel } from './chatStore.js';
    import ClaudeLogo from './ClaudeLogo.svelte';
    import ContextUsageChart from './ContextUsageChart.svelte';
    import { Modal, SettingsList, Row, Field, Input, Select, Textarea, Meter, Button, Icon, EmptyState, Toggle, Badge } from '@dlabsos/ui';
    import InfoTooltip from '@dlabsos/kernel/components/InfoTooltip.svelte';
    import { safeRenderer, escapeHtml } from '@dlabsos/kernel/lib/markdown.js';
    import { composerKeydown } from '@dlabsos/kernel/lib/formKeys.js';

    // ctx dari kernel (buildWidgetCtx) — { openWindow, theme, ui, apiBase }.
    // AiChat memutus import langsung ke internal kernel (dialogStore) & hardcode
    // URL API demi portabilitas paket: dialog lewat ctx.ui, base URL lewat ctx.apiBase.
    export let ctx;

    // Konfirmasi/dialog milik core — ctx.ui.confirm sudah di-scope ke surface ini
    // (cleanup otomatis). Base URL backend widget ai-chat: '/api/ai-chat'.
    const confirm = ctx.ui.confirm;
    const API_BASE = ctx.apiBase;

    // marked di-load lazy (dynamic import di onMount) supaya lib parser markdown
    // tidak ikut bundle boot kernel. Sampai siap, pesan ditampilkan sebagai teks
    // mentah ter-escape (fallback di renderMarkdown), lalu di-render ulang begitu
    // markedReady menyala (dilewatkan sebagai argumen ke renderMarkdown di
    // template supaya Svelte men-track perubahannya).
    let marked = null;
    let markedReady = false;

    // {@html renderMarkdown(...)} & extractContextChart(...) dipanggil INLINE di
    // template blok #each — tiap keystroke (draft berubah) blok itu dievaluasi
    // ulang untuk SEMUA pesan. Cache keyed-by-text bikin parse/ekstraksi cuma
    // sekali per teks pesan, bukan tiap ketikan.
    const mdCache = new Map();
    const chartCache = new Map();

    // Balasan Claude Code CLI (mis. /context) sering berupa markdown (heading,
    // tabel) — di-render apa adanya, TAPI HTML mentah dari model tidak
    // dipercaya begitu saja (single-user/localhost, tapi tetap defense-in-depth
    // murah). Aturannya di kernel/lib/markdown.js: tag asing tampil sebagai teks
    // harfiah, tak pernah dieksekusi dan tak pernah dibuang — membuangnya ikut
    // menelan kalimat di sekitarnya (marked melahap blok HTML sampai batas blok).
    function renderMarkdown(text, ready = markedReady) {
        const key = text ?? '';
        if (!ready || !marked) return escapeHtml(key);
        if (mdCache.has(key)) return mdCache.get(key);
        const html = marked.parse(key);
        mdCache.set(key, html);
        return html;
    }

    // Balasan /context punya tabel "Estimated usage by category" — daripada
    // ditampilkan sebagai tabel markdown mentah (susah dibaca sekilas), tabel
    // itu diekstrak lalu divisualisasikan pakai ContextUsageChart, sisa teks
    // (heading Model/Tokens, tabel Memory Files/Skills) tetap markdown biasa.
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

        const lines = match[1].trim().split('\n').slice(2); // buang baris header + separator "---"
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

    const EFFORT_LABELS = { low: 'Rendah', medium: 'Sedang', high: 'Tinggi', xhigh: 'Sangat Tinggi', max: 'Maks' };
    const DEFAULT_EFFORT = 'medium';
    const DEFAULT_MODEL = 'haiku';

    let rootEl;
    let inputEl;
    let bodyEl;
    // true begitu user men-scroll NAIK menjauh dari dasar — dipakai supaya
    // auto-scroll-ke-bawah (mis. setelah markdown lazy ter-render saat restore)
    // tak menyeret paksa user yang lagi baca pesan lama.
    let hasUserScrolled = false;
    let focused = false;
    let view = 'chat'; // 'chat' | 'history'
    let draft = '';

    // Memory — MEMORY.md yang dipelihara asisten (fakta durable tentang user). Section
    // di panel Pengaturan, dimuat saat modal dibuka & disimpan bareng tombol Simpan
    // utama (lihat saveSettings) — bukan tombol simpan sendiri.
    let memoryContent = '';
    let memoryDraft = '';
    let memoryLoading = false;
    $: memoryDirty = memoryDraft !== memoryContent;

    // Persona — PERSONA.md (identitas/gaya bicara custom asisten), file workspace
    // (bukan Setting DB) supaya asisten bisa self-edit lewat tool file-nya sendiri saat
    // user minta ganti identitas di chat. Kosong = pakai identitas dasar bawaan. Sama
    // seperti Memory: disimpan bareng tombol Simpan utama di panel Pengaturan.
    let personaContent = '';
    let personaDraft = '';
    let personaLoading = false;
    $: personaDirty = personaDraft !== personaContent;
    let sending = false;
    let isMultiline = false;
    let singleLineHeight = 0;
    let lastInputHeight = null; // tinggi px terakhir yg diterapkan (utk transisi mulus autoGrow)
    // Fallback sinkron dengan AiChatService::MODELS/EFFORT_LEVELS (backend) —
    // dipakai sebagai isi awal supaya pill/menu model tidak kosong sesaat
    // kalau panel difokuskan sebelum fetch /api/ai-chat/models selesai.
    // Fetch di onMount tetap jalan untuk tetap sinkron kalau backend berubah.
    let models = [
        { id: 'fable', name: 'Fable 5', desc: 'Untuk tantangan terberat Anda' },
        { id: 'opus', name: 'Opus 4.8', desc: 'Untuk tugas kompleks' },
        { id: 'sonnet', name: 'Sonnet 5', desc: 'Paling efisien untuk tugas sehari-hari' },
        { id: 'haiku', name: 'Haiku 4.5', desc: 'Tercepat untuk jawaban cepat' },
    ];
    let efforts = ['low', 'medium', 'high', 'xhigh', 'max'];
    let modelMenuOpen = false;
    let modelMenuView = 'main'; // 'main' | 'effort'
    let modelTriggerEl;

    // Daftar "/" command (command bawaan CLI yang aman dipanggil headless +
    // skill project/user/plugin yang ditemukan AiChatService::listCommands()) —
    // dipakai buat dropdown autocomplete waktu user ngetik "/" di textarea.
    let commands = [];
    let commandActiveIndex = 0;
    let commandMenuDismissed = false;

    // Panel Pengaturan (rate limit, cost cap, provider/model default, persona) —
    // dimuat dari GET /api/ai-chat/settings, diedit di `settingsDraft` (salinan
    // terpisah dari `settingsData` supaya "Batal" bisa buang perubahan tanpa refetch).
    const PROVIDER_OPTIONS = [
        { value: 'claude', label: 'Claude Code' },
        { value: 'codex', label: 'Codex' },
    ];
    let settingsOpen = false;
    let settingsLoading = false;
    let settingsSaving = false;
    let settingsError = '';
    let settingsData = null;
    let settingsDraft = null;
    $: modelOptions = settingsDraft?.providers?.[settingsDraft.default_provider]?.models ?? [];

    // Preferensi tampilan biaya (currency/kurs) — dimuat ambient di onMount (bukan cuma
    // waktu panel Pengaturan dibuka) supaya meta token/biaya di tiap bubble pesan (lihat
    // formatCost, dipakai di template #each pesan) sudah bisa format Rp sejak awal.
    let usagePrefs = { currency: 'usd', usd_to_idr_rate: 16300 };

    // `prefs` default ke usagePrefs (tersimpan) — dioverride settingsDraft di modal
    // Pengaturan supaya ganti currency langsung kepreview sebelum disimpan.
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
            settingsError = 'Gagal memuat pengaturan.';
        } finally {
            settingsLoading = false;
        }
        loadMemory();
        loadPersona();
    }

    function closeSettings() {
        settingsOpen = false;
    }

    // Ganti provider di draft → ikut lompat ke default_model provider itu, supaya
    // select model tidak nyangkut nilai model provider sebelumnya.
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
        if (!res.ok) throw new Error(data?.message || `Request gagal (${res.status})`);
        settingsData = data;
        usagePrefs = { currency: data.currency, usd_to_idr_rate: data.usd_to_idr_rate };
    }

    // Simpan Memory/Persona SEKALIAN lewat tombol "Simpan" utama (kalau ada draft
    // yang belum tersimpan) — user tidak perlu tombol simpan terpisah tiap section,
    // satu klik "Simpan" di footer beresin semuanya.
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
            ctx.ui?.toast?.('Pengaturan asisten tersimpan');
        } catch (error) {
            settingsError = error.message || 'Gagal menyimpan pengaturan.';
        } finally {
            settingsSaving = false;
        }
    }

    onMount(() => {
        if (inputEl) singleLineHeight = inputEl.scrollHeight;

        // Restore: begitu panel di-mount ulang (window reload) & sesi tersimpan
        // (localStorage) punya pesan, langsung ke pesan terakhir.
        tick().then(scrollToBottom);

        import('marked')
            .then((mod) => {
                marked = mod.marked;
                marked.use({ gfm: true, breaks: true, renderer: safeRenderer(mod) });
                markedReady = true; // trigger re-render pesan (lihat renderMarkdown di template)
                // marked di-load lazy → tinggi tiap pesan bertambah setelah
                // markdown benar-benar ter-render; tanpa scroll ulang di sini,
                // posisi berhenti di tinggi PRA-render (teks mentah) sehingga
                // kelihatan tak mentok ke pesan terakhir. Skip kalau user sudah
                // scroll naik sendiri (jangan seret paksa).
                if (!hasUserScrolled) tick().then(scrollToBottom);
            })
            .catch(() => {});

        fetch(`${API_BASE}/models`)
            .then((res) => res.json())
            .then((data) => {
                if (data.models?.length) models = data.models;
                if (data.efforts?.length) efforts = data.efforts;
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

    $: sessions = $chatState.sessions;
    $: activeSession = sessions.find((s) => s.id === $chatState.activeSessionId) ?? null;
    $: selectedModelInfo = models.find((m) => m.id === $chatState.model) ?? null;
    $: selectedEffortLabel = EFFORT_LABELS[$chatState.effort] ?? $chatState.effort;
    // Menu command aktif selama draft masih persis "/" + nama command yang
    // lagi diketik (belum ada spasi) — begitu user lanjut ngetik argumen
    // (ada spasi), dianggap sudah selesai memilih command, menu tertutup.
    $: commandMatch = /^\/([a-zA-Z0-9_-]*)$/.exec(draft);
    $: commandQuery = commandMatch ? commandMatch[1].toLowerCase() : null;
    $: filteredCommands =
        commandQuery === null ? [] : commands.filter((c) => c.name.toLowerCase().includes(commandQuery)).slice(0, 8);
    $: showCommandMenu = focused && commandQuery !== null && filteredCommands.length > 0 && !commandMenuDismissed;
    // Panel dianggap "punya isi" (dan boleh dirender) kalau sedang fokus,
    // atau kalau sesi aktif sudah punya pesan — supaya riwayat obrolan tetap
    // kelihatan (meski transparan/ambient) waktu kotak chat kehilangan fokus.
    $: hasBody = focused || (activeSession && activeSession.messages.length > 0);

    function scrollToBottom() {
        if (bodyEl) bodyEl.scrollTop = bodyEl.scrollHeight;
    }

    // Lacak apakah user sudah scroll naik (menjauh dari dasar) — >40px dari
    // bawah dianggap "lagi baca ke atas", jadi auto-scroll restore tak memaksa
    // turun. scrollToBottom() sendiri memicu handler ini & mereset ke false
    // (posisi mentok bawah), jadi konsisten.
    function onBodyScroll() {
        if (!bodyEl) return;
        hasUserScrolled = bodyEl.scrollHeight - bodyEl.scrollTop - bodyEl.clientHeight > 40;
    }

    function ensureSession() {
        if (!activeSession) createSession();
    }

    async function handleFocusIn() {
        // "focusin" bubble ke rootEl setiap kali fokus pindah ke elemen mana pun
        // DI DALAM panel (termasuk klik tombol di view Riwayat, mis. "Hapus
        // semua") — bukan cuma waktu panel pertama kali dibuka. Reset view ke
        // 'chat' HARUS cuma terjadi sekali, waktu panel baru transisi dari
        // blur→fokus, bukan tiap kali fokus berpindah antar elemen di dalamnya.
        // Sebelumnya reset ini unconditional, jadi klik tombol apa pun di view
        // Riwayat langsung menghapus tombol itu dari DOM (via view→'chat')
        // SEBELUM event click-nya sendiri sempat jalan — tombolnya jadi
        // seakan-akan tidak berfungsi.
        if (!focused) {
            view = 'chat';
        }
        focused = true;
        ensureSession();
        await tick();
        scrollToBottom();
    }

    function handleFocusOut() {
        // focusout terjadi sebelum focus target baru "settle" di beberapa
        // browser — tunda satu frame lalu cek activeElement sungguhan,
        // supaya pindah fokus antar elemen DI DALAM panel (klik tombol
        // Riwayat/kirim) tidak dianggap "keluar fokus".
        requestAnimationFrame(() => {
            if (rootEl && !rootEl.contains(document.activeElement)) {
                focused = false;
                modelMenuOpen = false;
                // Panel yang ambient (gak fokus) harusnya selalu nampilin
                // chat, bukan nyangkut di view Riwayat yang ikut jadi pudar —
                // kalau lagi buka Riwayat terus kehilangan fokus, baliknya ke
                // chat, sama seperti kondisi ambient normal.
                view = 'chat';
            }
        });
    }

    function focusInputIfBackground(event) {
        // Klik di area kosong body/panel (bukan tombol/bubble pesan) —
        // langsung fokuskan input supaya user bisa ketik di mana pun dia klik.
        if (event.target === event.currentTarget) inputEl?.focus();
    }

    // Textarea tumbuh mengikuti isi (sampai batas max-height di CSS), supaya
    // Shift+Enter (baris baru, lihat handleKeydown) kelihatan hasilnya.
    // Trik transisi mulus: ukur scrollHeight dgn height:auto (reflow, TANPA paint),
    // lalu kembalikan ke tinggi lama & set target di rAF berikutnya → CSS
    // `transition: height` menangkap perubahan lama→baru (bukan loncat ke auto).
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
        if (!text || sending) return;
        ensureSession();
        const sessionId = $chatState.activeSessionId;
        appendMessage(sessionId, { role: 'user', text, time: Date.now() });
        draft = '';
        sending = true;
        isMultiline = false;
        await tick();
        if (inputEl) inputEl.style.height = 'auto';
        scrollToBottom();

        try {
            const res = await fetch(`${API_BASE}/${sessionId}/message`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ text, model: $chatState.model, effort: $chatState.effort }),
            });
            const data = await res.json().catch(() => null);
            if (!res.ok) {
                throw new Error(data?.message || `Request gagal (${res.status})`);
            }
            appendMessage(sessionId, {
                role: 'ai',
                text: data.reply || '(kosong)',
                time: Date.now(),
                usage: data.usage ?? null,
                costUsd: typeof data.cost_usd === 'number' ? data.cost_usd : null,
            });
        } catch (error) {
            appendMessage(sessionId, {
                role: 'ai',
                text: `⚠️ ${error.message || 'Gagal menghubungi Claude Code CLI.'}`,
                time: Date.now(),
            });
        } finally {
            sending = false;
            await tick();
            scrollToBottom();
        }
    }

    // Menu slash-command didahulukan lewat `before` composerKeydown — Arrow/Enter/Tab/
    // Escape dipakai memilih command, bukan mengirim. Kirim (Enter/Cmd-Ctrl+Enter, aman
    // dari IME) baru ditangani composerKeydown sendiri kalau menu tak menyerap event-nya.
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
        createSession();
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
            // biarkan draft apa adanya kalau gagal fetch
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
            // biarkan draft apa adanya kalau gagal fetch
        } finally {
            personaLoading = false;
        }
    }

    async function pickSession(id) {
        selectSession(id);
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
            message: `Hapus semua riwayat obrolan (${sessions.length} sesi)? Tindakan ini tidak bisa dibatalkan.`,
            confirmLabel: 'Hapus semua',
        });
        if (!ok) return;
        clearSessions();
    }

    function toggleModelMenu() {
        modelMenuOpen = !modelMenuOpen;
        modelMenuView = 'main';
    }

    // Svelte membongkar tombol yang barusan diklik tiap kali blok
    // {#if modelMenuView}/{#if modelMenuOpen} berpindah cabang (mis. klik
    // "Upaya" menghapus tombolnya sendiri dari DOM). Browser lalu memindah
    // fokus ke <body>, dan handleFocusOut salah mengira itu klik keluar
    // panel — seluruh panel jadi kolaps ke ambient. Fix: tiap kali blok itu
    // berpindah, refocus tombol trigger (elemen yang selalu ada) via tick().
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
        if (diffMin < 1) return 'baru saja';
        if (diffMin < 60) return `${diffMin}m lalu`;
        const diffHour = Math.round(diffMin / 60);
        if (diffHour < 24) return `${diffHour}j lalu`;
        return `${Math.round(diffHour / 24)}h lalu`;
    }
</script>

<div class="ai-chat" bind:this={rootEl} on:focusin={handleFocusIn} on:focusout={handleFocusOut}>
    <div class="ai-panel" class:is-ambient={!focused}>
        {#if hasBody}
            {#if view === 'chat'}
                {#if activeSession && (activeSession.messages.length > 0 || sending)}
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
                                    <div class="ai-msg-meta" aria-label="Pemakaian context & biaya pesan ini">
                                        <span title="Token masuk (prompt/context)">↑{formatTokens(msg.usage.input_tokens)}</span>
                                        <span title="Token keluar (balasan)">↓{formatTokens(msg.usage.output_tokens)}</span>
                                        {#if msg.costUsd}<span title="Biaya giliran ini">{formatCost(msg.costUsd)}</span>{/if}
                                    </div>
                                {/if}
                            {:else}
                                <div class="ai-msg {msg.role}" in:fly={{ y: 8, duration: 220, easing: cubicOut }}>{msg.text}</div>
                            {/if}
                        {/each}
                        {#if sending}
                            <div class="ai-msg ai is-typing" aria-label="Sedang mengetik" in:fly={{ y: 8, duration: 220, easing: cubicOut }}>
                                <span></span><span></span><span></span>
                            </div>
                        {/if}
                    </div>
                {/if}
            {:else}
                <div class="ai-body" on:click={focusInputIfBackground}>
                    {#if sessions.length === 0}
                        <div class="ai-empty"><EmptyState compact>Belum ada riwayat obrolan.</EmptyState></div>
                    {:else}
                        <div class="ai-history-header">
                            <span class="ai-history-count">{sessions.length} sesi</span>
                            <button type="button" class="ai-history-clear" on:click={clearAllSessions}>Hapus semua</button>
                        </div>
                        {#each sessions as s (s.id)}
                            <button
                                type="button"
                                class="ai-history-row"
                                class:is-active={s.id === $chatState.activeSessionId}
                                on:click={() => pickSession(s.id)}
                            >
                                <span class="ai-history-dot" class:active={s.id === $chatState.activeSessionId}></span>
                                <span class="ai-history-text">
                                    <span class="ai-history-title">{s.title || 'Obrolan baru'}</span>
                                    <span class="ai-history-preview">{s.messages[s.messages.length - 1]?.text ?? 'Belum ada pesan'}</span>
                                </span>
                                <span class="ai-history-time">{relativeTime(s.updatedAt)}</span>
                                <span
                                    class="ai-history-remove"
                                    role="button"
                                    tabindex="0"
                                    on:click={(e) => removeSession(s.id, e)}
                                    on:keydown={(e) => e.key === 'Enter' && removeSession(s.id, e)}
                                    aria-label="Hapus sesi"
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
                    placeholder={activeSession && activeSession.messages.length > 0 ? 'Ketik pesan...' : 'Ketik aja Om! jangan malu-malu.'}
                    bind:value={draft}
                    bind:this={inputEl}
                    on:keydown={handleKeydown}
                    on:input={autoGrow}
                ></textarea>
            </div>
            {#if hasBody}
                <div class="ai-footer-actions">
                    <div class="ai-footer-left">
                        <button type="button" class="ai-footer-btn" class:is-active={view === 'history'} on:click={openHistory}><Icon name="history" size={14} strokeWidth={1.9} /> Riwayat</button>
                        <Button variant="ghost" size="sm" icon="plus" on:click={startNewSession}>Obrolan baru</Button>
                        <Button variant="ghost" size="sm" icon="settings" on:click={openSettings}>Pengaturan</Button>
                    </div>

                    <div class="ai-model-select">
                        <button type="button" class="ai-model-trigger" bind:this={modelTriggerEl} on:click={toggleModelMenu} aria-expanded={modelMenuOpen}>
                            <span class="ai-model-name">{selectedModelInfo?.name ?? $chatState.model}</span>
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
                                                    {#if m.id === DEFAULT_MODEL}
                                                        <span class="ai-model-tag">Bawaan</span>
                                                    {/if}
                                                </span>
                                                <span class="ai-model-option-desc">{m.desc}</span>
                                            </span>
                                            {#if m.id === $chatState.model}
                                                <span class="ai-model-check">✓</span>
                                            {/if}
                                        </button>
                                    {/each}
                                    <div class="ai-model-divider"></div>
                                    <button type="button" class="ai-model-row" on:click={openEffortView}>
                                        <span>Upaya</span>
                                        <span class="ai-model-row-value">{selectedEffortLabel} ›</span>
                                    </button>
                                {:else}
                                    <button type="button" class="ai-model-row ai-model-back" on:click={backToMainView}>‹ Upaya</button>
                                    <p class="ai-model-desc">
                                        Upaya yang lebih tinggi berarti respons yang lebih menyeluruh, tetapi
                                        membutuhkan waktu lebih lama dan menggunakan batas Anda lebih cepat.
                                    </p>
                                    {#each efforts as e (e)}
                                        <button type="button" class="ai-model-option" on:click={() => pickEffort(e)}>
                                            <span class="ai-model-option-inline">
                                                <span class="ai-model-option-name">{EFFORT_LABELS[e] ?? e}</span>
                                                {#if e === DEFAULT_EFFORT}
                                                    <span class="ai-model-tag">Bawaan</span>
                                                {/if}
                                            </span>
                                            {#if e === $chatState.effort}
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
    <Modal bare shadow={false} label="Pengaturan asisten" zIndex={2100} on:backdrop={closeSettings}>
        <!-- Modal dipakai `bare` (lihat komentar CSS .ai-settings) — form dibuat sendiri
             biar Enter di salah satu field (mis. batas biaya) langsung Simpan. Satu form
             karena semua field di sini disimpan bareng lewat SATU aksi (saveSettings). -->
        <form class="ai-settings" on:submit|preventDefault={saveSettings}>
            <div class="ai-settings-header">
                <h2>Pengaturan asisten</h2>
                <Button type="button" variant="ghost" size="sm" on:click={closeSettings} aria-label="Tutup">✕</Button>
            </div>

            {#if settingsLoading}
                <p class="ai-settings-hint ai-settings-fallback">Memuat…</p>
            {:else if settingsDraft}
                <div class="ai-settings-body">
                    <h3 class="ai-settings-group-title">Koneksi Claude Code</h3>
                    <SettingsList>
                        <Row icon="power" title="Aktifkan asisten">
                            <svelte:fragment slot="badges">
                                <InfoTooltip text="Mati = semua pesan ditolak sebelum sampai ke CLI. Nyalakan setelah status di bawah hijau." />
                            </svelte:fragment>
                            <svelte:fragment slot="trailing">
                                <Toggle bind:checked={settingsDraft.enabled} />
                            </svelte:fragment>
                        </Row>
                        <Row icon="terminal" title="Claude Code CLI" description={settingsData?.connection?.claude_cli || 'Tidak ditemukan di PATH maupun folder instalasi yang lazim'}>
                            <svelte:fragment slot="trailing">
                                <Badge variant={settingsData?.connection?.claude_detected ? 'success' : 'warn'}>
                                    {settingsData?.connection?.claude_detected ? 'Terdeteksi' : 'Tidak ada'}
                                </Badge>
                            </svelte:fragment>
                        </Row>
                        <Row icon="activity" title="Daemon aichatd" description={settingsData?.connection?.daemon_running ? `Jalan — ${settingsData.connection.active_sessions} sesi aktif, auth: ${settingsData.connection.auth || '-'}` : 'Mati — jalankan `php artisan daemon:sync` atau lihat widgets/AiChat/daemon/ai-chat/README.md'}>
                            <svelte:fragment slot="trailing">
                                <Badge variant={settingsData?.connection?.daemon_running ? 'success' : 'warn'}>
                                    {settingsData?.connection?.daemon_running ? 'Terhubung' : 'Mati'}
                                </Badge>
                            </svelte:fragment>
                        </Row>
                    </SettingsList>

                    {#if settingsData && Number(settingsDraft.daily_cost_cap) > 0}
                        <Field label="Terpakai hari ini">
                            <span class="ai-usage-value" slot="label-end">
                                {formatCost(settingsData.spent_today, settingsDraft)} / {formatCost(settingsDraft.daily_cost_cap, settingsDraft)}
                            </span>
                            <div class="ai-usage-meter">
                                <Meter value={settingsData.spent_today} max={Math.max(Number(settingsDraft.daily_cost_cap), 0.01)} />
                            </div>
                        </Field>
                    {/if}

                    <h3 class="ai-settings-group-title">Provider & Model</h3>
                    <SettingsList>
                        <Row icon="bot" title="Provider">
                            <svelte:fragment slot="badges">
                                <InfoTooltip text="CLI yang merespons pesan kalau tidak dipilih manual di chat" />
                            </svelte:fragment>
                            <svelte:fragment slot="trailing">
                                <Select
                                    size="sm"
                                    options={PROVIDER_OPTIONS}
                                    bind:value={settingsDraft.default_provider}
                                    on:change={onProviderChange}
                                />
                            </svelte:fragment>
                        </Row>
                        <Row icon="bot" title="Model default">
                            <svelte:fragment slot="badges">
                                <InfoTooltip text="Dipakai kalau tidak dipilih manual di chat" />
                            </svelte:fragment>
                            <svelte:fragment slot="trailing">
                                {#if modelOptions.length}
                                    <Select size="sm" options={modelOptions} bind:value={settingsDraft.default_model} />
                                {:else}
                                    <Input size="sm" placeholder="mis. sonnet" bind:value={settingsDraft.default_model} />
                                {/if}
                            </svelte:fragment>
                        </Row>
                    </SettingsList>

                    <Field label="Instruksi tambahan">
                        <svelte:fragment slot="label-end">
                            <InfoTooltip text="Digabung ke system prompt tiap obrolan baru — kosongkan kalau tidak perlu. Untuk ganti identitas/gaya bicara asisten, pakai bagian Persona di bawah." />
                        </svelte:fragment>
                        <Textarea rows={3} placeholder="mis. selalu jawab singkat & pakai bahasa Jawa Timuran" bind:value={settingsDraft.system_message} />
                    </Field>

                    <Field label="Memory" hint={memoryDirty ? 'Belum tersimpan — ikut kesimpan pas klik Simpan di bawah' : ''}>
                        <svelte:fragment slot="label-end">
                            <InfoTooltip text="Fakta durable yang diingat asisten tentangmu. Asisten memperbaruinya sendiri saat mengobrol — kamu juga bisa mengeditnya langsung di sini." />
                        </svelte:fragment>
                        <Textarea
                            rows={6}
                            bind:value={memoryDraft}
                            placeholder={memoryLoading ? 'Memuat…' : 'Belum ada memory. Asisten akan mengisinya seiring waktu.'}
                            disabled={memoryLoading}
                        />
                    </Field>

                    <Field label="Persona" hint={personaDirty ? 'Belum tersimpan — ikut kesimpan pas klik Simpan di bawah' : ''}>
                        <svelte:fragment slot="label-end">
                            <InfoTooltip text="Identitas & gaya bicara custom asisten (PERSONA.md). Kosong = pakai identitas dasar bawaan. Bisa diminta lewat chat (&quot;ganti personamu jadi...&quot;) — asisten akan menulis ke sini sendiri — atau diedit manual di sini." />
                        </svelte:fragment>
                        <Textarea
                            rows={6}
                            bind:value={personaDraft}
                            placeholder={personaLoading ? 'Memuat…' : 'Kosong — pakai identitas dasar bawaan.'}
                            disabled={personaLoading}
                        />
                    </Field>

                    <h3 class="ai-settings-group-title">Biaya & Batas</h3>
                    <SettingsList>
                        <Row icon="dollar-sign" title="Mata uang tampilan">
                            <svelte:fragment slot="badges">
                                <InfoTooltip text="Biaya CLI selalu dihitung dalam USD — ini cuma konversi tampilan" />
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
                            <Row icon="dollar-sign" title="Kurs USD → IDR">
                                <svelte:fragment slot="badges">
                                    <InfoTooltip text="Dipakai buat konversi tampilan biaya ke Rupiah" />
                                </svelte:fragment>
                                <svelte:fragment slot="trailing">
                                    <Input size="sm" type="number" min="1" step="50" bind:value={settingsDraft.usd_to_idr_rate} />
                                </svelte:fragment>
                            </Row>
                        {/if}
                        <Row icon="dollar-sign" title="Batas biaya harian (USD)">
                            <svelte:fragment slot="badges">
                                <InfoTooltip text="Tolak pesan baru kalau biaya CLI hari ini mencapai batas · 0 = nonaktif" />
                            </svelte:fragment>
                            <svelte:fragment slot="trailing">
                                <Input size="sm" type="number" min="0" step="0.5" bind:value={settingsDraft.daily_cost_cap} />
                            </svelte:fragment>
                        </Row>
                        <Row icon="gauge" title="Batas pesan / menit">
                            <svelte:fragment slot="badges">
                                <InfoTooltip text="Anti-spam pengiriman beruntun per sesi · 0 = nonaktif" />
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
                    <Button type="button" on:click={closeSettings}>Batal</Button>
                    <Button type="submit" variant="primary" loading={settingsSaving}>Simpan</Button>
                </div>
            {:else}
                <p class="ai-settings-error ai-settings-fallback">{settingsError || 'Gagal memuat pengaturan.'}</p>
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
        /* Panel menempel bawah slot (mengikuti posisi lama tengah-bawah), tapi
           sekarang di dalam wadah fluid (slot grid), bukan viewport penuh. */
        justify-content: flex-end;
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
        /* Fluid — mengisi persis area yang direservasi grid (colSpan/rowSpan),
           bukan lagi width:min(38rem,...) lepas dari viewport. Resize handle
           di WidgetHost.svelte yang sekarang mengatur ukurannya. */
        width: 100%;
        max-height: 100%;
        display: flex;
        flex-direction: column;
        border-radius: 1.1rem;
        border: 1px solid var(--dlabsos-surface-border);
        background: var(--dlabsos-surface-strong);
        backdrop-filter: blur(4px) saturate(180%);
        box-shadow: 0 1px 2px rgb(15 23 42 / 0.08), 0 24px 48px -14px rgb(15 23 42 / 0.4);
        transition: background 0.28s ease, box-shadow 0.28s ease, border-color 0.28s ease, backdrop-filter 0.28s ease;
    }

    /* Kotak chat kehilangan fokus — panel-nya (card di sekitar body/footer-
       actions) benar-benar transparan (menyatu ke wallpaper), BUKAN cuma
       waktu ada riwayat pesan. Kalau sesi masih kosong, ai-body malah tidak
       dirender sama sekali (lihat markup), jadi yang kelihatan cuma pill
       input polos — tidak ada "card" kosong nempel di baliknya. Kalau ada
       riwayat pesan, teksnya tetap kelihatan (fade ke atas di .ai-body).
       Baris input tetap solid & bisa langsung diketik (lihat .ai-input-row
       di bawah, sengaja tidak ikut mewarisi transparansi panel ini). */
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
        /* top > gap-antar-pesan > bottom — supaya jarak awal panel, antar
           bubble, dan menuju chatbox punya hierarki yang jelas, bukan
           sama-sama numpuk jadi satu jarak yang janggal. */
        padding: 1.1rem 0.9rem 0.5rem;
        display: flex;
        flex-direction: column;
        gap: 0.6rem;
        transition: mask-image 0.28s ease, -webkit-mask-image 0.28s ease;
        /* Panel dibatasi tinggi (max-height di .ai-panel) supaya gak nabrak
           keluar layar waktu riwayat panjang, tapi scrollbar-nya sengaja
           disembunyikan visual — tetap bisa di-scroll (wheel/trackpad),
           cuma gak ada garis scroll yang keliatan mengganggu. */
        scrollbar-width: none;
        -ms-overflow-style: none;
    }

    .ai-body::-webkit-scrollbar {
        display: none;
    }

    /* Pesan makin ke atas (makin lama) makin transparan waktu ambient —
       hanya baris paling bawah/terbaru yang tetap jelas terbaca. */
    .ai-panel.is-ambient .ai-body {
        mask-image: linear-gradient(to top, black 20%, transparent 92%);
        -webkit-mask-image: linear-gradient(to top, black 20%, transparent 92%);
    }

    /* Center-only: warna & font dari <EmptyState compact> (.dlabsos-empty). */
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
        background: var(--dlabsos-panel-bg-muted);
        border: 1px solid var(--dlabsos-panel-border);
        color: var(--dlabsos-text);
        border-bottom-left-radius: 0.3rem;
    }

    .ai-msg.user {
        align-self: flex-end;
        background: linear-gradient(135deg, var(--dlabsos-blue), #1c6fa0);
        color: #fff;
        border-bottom-right-radius: 0.3rem;
    }

    /* Balasan AI di-render dari markdown (lihat renderMarkdown) — style
       elemen hasil parse marked supaya konsisten dengan token desain kita,
       BUKAN niru tampilan box-drawing CLI interaktif. */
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
        /* th/td di bawah sudah punya border 4-sisi sendiri — netralkan bingkai
           baseline :where(table) biar tepi luar tak jadi 2px. */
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

    /* Meta pemakaian per pesan AI (token in/out + biaya giliran itu) — baris kecil
       nempel di bawah bubble, sejajar kiri sama seperti bubble AI itu sendiri. */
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
        background: var(--dlabsos-surface-strong);
        backdrop-filter: blur(4px) saturate(180%);
        box-shadow: 0 1px 2px rgb(15 23 42 / 0.08), 0 20px 40px -14px rgb(15 23 42 / 0.4);
        animation: ai-panel-in 140ms cubic-bezier(0.16, 1, 0.3, 1);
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

    /* Baris input SENGAJA tidak ikut style .is-ambient di atas — ini yang
       harus tetap solid/terbaca & siap diketik kapan pun, fokus atau tidak. */
    .ai-input-row {
        display: flex;
        /* Single-line: avatar & teks sejajar TENGAH (rapi utk 1 baris). */
        align-items: center;
        gap: 0.5rem;
        padding: 0.4rem 0.75rem 0.4rem 0.6rem;
        border-radius: 1.25rem;
        background: var(--dlabsos-input-bg);
        border: 1px solid var(--dlabsos-panel-border);
    }

    /* Multi-baris: avatar naik ke ATAS (menandai awal pesan), teks tumbuh ke
       bawah — avatar tak lagi mengambang di tengah kotak yang memanjang. */
    .ai-input-row.is-multiline {
        align-items: flex-start;
    }

    .ai-input-row textarea {
        flex: 1;
        resize: none;
        overflow-y: auto;
        /* Batalkan min-height:4rem dari baseline native <textarea> — input chat ini
           kompak & auto-grow (tinggi diatur JS), bukan textarea multi-baris biasa. */
        min-height: 0;
        max-height: 8rem;
        /* Tinggi diubah imperatif oleh autoGrow() via rAF; transisi bikin
           pertumbuhan/penyusutan multi-baris mulus, bukan meloncat. */
        transition: height 0.16s ease-out;
        border: none;
        background: transparent;
        outline: none;
        box-shadow: none;
        appearance: none;
        font-family: inherit;
        font-size: 0.82rem;
        line-height: 1.4;
        color: var(--dlabsos-text);
        padding: 0;
        /* Sembunyikan scrollbar (yg berkedip saat transisi tinggi) — konten tetap
           bisa di-scroll via wheel kalau draft melebihi max-height. */
        scrollbar-width: none; /* Firefox */
    }
    .ai-input-row textarea::-webkit-scrollbar { display: none; } /* WebKit/Chrome */

    .ai-input-row textarea:focus,
    .ai-input-row textarea:focus-visible {
        outline: none;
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

    /* Sama seperti .ai-body — ikut memudar waktu ambient (out of focus),
       cuma baris input (.ai-input-row) yang tidak ikut. */
    .ai-panel.is-ambient .ai-footer-actions {
        opacity: 0.35;
    }

    .ai-footer-btn {
        display: inline-flex;
        align-items: center;
        gap: 0.3rem;
        border: none;
        background: transparent;
        color: var(--dlabsos-text-muted);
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
        background: var(--dlabsos-surface-strong);
        backdrop-filter: blur(4px) saturate(180%);
        box-shadow: 0 1px 2px rgb(15 23 42 / 0.08), 0 20px 40px -14px rgb(15 23 42 / 0.4);
        animation: ai-panel-in 140ms cubic-bezier(0.16, 1, 0.3, 1);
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
        color: var(--dlabsos-text-muted);
        background: var(--dlabsos-panel-bg-muted);
        border: 1px solid var(--dlabsos-panel-border);
        padding: 0.1rem 0.4rem;
        border-radius: 0.35rem;
    }

    /* Modal core dipakai dgn `bare` (chrome:false) supaya panel ini yg atur bingkai
       sendiri — perlu karena modal ini scrollable (banyak field): header (judul+close)
       & footer (Batal/Simpan) harus tetap kelihatan, cuma `.ai-settings-body` yg discroll.
       Kalau dibiarkan pakai chrome bawaan Modal (.dlabsos-modal { overflow-y:auto }),
       SELURUH panel termasuk header/footer ikut scroll bareng konten — pola yg sama
       dipakai BackgroundPickerDialog (kernel/desktop/) utk masalah yg sama. */
    .ai-settings {
        /* .ai-settings kini <form> — nol-kan margin bawaan UA (sama pola dgn Modal core). */
        margin: 0;
        width: min(34rem, calc(100vw - 2rem));
        /* Lebih kecil dari max-height 85vh milik .dlabsos-modal (chrome Modal core,
           masih aktif meski `bare` — cuma bg/border/padding yg di-reset) — supaya
           panel ini SELALU muat di dalam cap-nya & modal luar tidak pernah perlu
           scroll sendiri (nested scroll = border/judul ikut ke-scroll, lihat komentar
           di .ai-settings-header). */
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

    /* Judul grup (pola section-header daftar Settings macOS) — kecil & muted di
       atas SettingsList. Margin bawah negatif menutup sebagian gap body (space-5)
       supaya judul menempel ke grupnya, bukan mengambang di tengah. */
    .ai-settings-group-title {
        margin: 0 0 calc(var(--dlabsos-space-4) - var(--dlabsos-space-5));
        padding-left: var(--dlabsos-space-1);
        font-size: var(--dlabsos-fs-sm);
        font-weight: 600;
        color: var(--dlabsos-text-muted);
    }

    .ai-settings-body {
        /* flex-basis "auto" (BUKAN flex:1 = flex-basis 0%) — dgn parent yg tingginya
           "auto dibatasi max-height" (bukan height tetap), flex-basis:0% bikin item
           ini dihitung mulai dari tinggi 0 lalu gagal tumbuh (flex-grow butuh free
           space yg tidak ada di container auto-height), hasilnya body collapse ke ~0
           tinggi & seluruh form di dalamnya kelihatan "hilang". flex-basis:auto pakai
           tinggi konten sbg basis, baru di-shrink kalau kepentok max-height parent. */
        flex: 1 1 auto;
        min-height: 0;
        overflow-y: auto;
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-5);
        padding: 0 var(--dlabsos-space-5) var(--dlabsos-space-5);
    }

    /* Body ini flex-column dgn tinggi dibatasi (max-height) → flex-shrink default
       memangkas anak yg boleh menyusut biar semua "muat". SettingsList (.dlabsos-list)
       punya overflow:hidden, jadi min-height-nya otomatis 0 & disusutkan sampai ~2px
       (Row di dalamnya keklip → "form hilang"). Kunci: anak body TIDAK boleh menyusut,
       biar tinggi natural & body-nya yg scroll. */
    .ai-settings-body > :global(*) {
        flex-shrink: 0;
    }

    .ai-settings-hint {
        margin: 0;
        font-size: var(--dlabsos-fs-md);
        color: var(--dlabsos-text-muted);
    }

    /* Nilai "terpakai / cap" di slot label-end Field — didorong ke ujung kanan
       baris label (margin-left:auto, .dlabsos-field-label sudah flex). Mono +
       muted supaya angka enak dibaca sejajar, konsisten dgn meta token lain. */
    .ai-usage-value {
        margin-left: auto;
        font-family: var(--font-mono);
        font-size: var(--dlabsos-fs-sm);
        color: var(--dlabsos-text-muted);
    }

    /* Bar biaya pakai gradient biru→hijau seperti bar rail widget metrics
       (StorageWidget/CPUWidget) — override HANYA di sini. Meter kini komponen scoped
       DI DALAM @layer dlabsos.components → override plugin ini (unlayered) menang atas
       SEMUA rule Meter termasuk varian .is-warn/.is-danger, tanpa perlu mendaftar tiap
       varian atau !important. Ancestor .ai-usage-meter tetap agar override ini hanya
       kena meter di widget ini (bukan bocor ke Meter plugin lain). */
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
