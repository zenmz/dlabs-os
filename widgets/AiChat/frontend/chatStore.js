// State chat AI mengambang (AiChat.svelte) — pola sama seperti windowStore.js:
// writable + persist localStorage lewat subscribe. Riwayat sesi & pesan
// tersimpan per-browser (belum sinkron ke backend — belum ada endpoint AI).
import { writable, get } from 'svelte/store';

const STORAGE_KEY = 'workspace.chat.v1';

const DEFAULT_STATE = { sessions: [], activeSessionId: null, model: 'haiku', effort: 'medium' };

function loadPersisted() {
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        if (!raw) return { ...DEFAULT_STATE };
        const parsed = JSON.parse(raw);
        if (!Array.isArray(parsed.sessions)) return { ...DEFAULT_STATE };
        return { ...DEFAULT_STATE, ...parsed };
    } catch {
        return { ...DEFAULT_STATE };
    }
}

export const chatState = writable(loadPersisted());

chatState.subscribe((value) => {
    try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
    } catch {
        // localStorage penuh/diblokir — riwayat cukup hidup di memori untuk sesi ini.
    }
});

function genId() {
    return `s${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
}

export function createSession() {
    // Sesi aktif yang masih kosong (belum ada pesan) dianggap "masih fresh" —
    // klik "+ Obrolan baru" berulang tidak boleh numpuk banyak sesi kosong,
    // cukup pakai ulang yang sudah ada.
    const current = get(chatState);
    const active = current.sessions.find((s) => s.id === current.activeSessionId);
    if (active && active.messages.length === 0) {
        return active.id;
    }

    const id = genId();
    chatState.update((state) => ({
        ...state,
        sessions: [{ id, title: 'Obrolan baru', messages: [], updatedAt: Date.now() }, ...state.sessions],
        activeSessionId: id,
    }));
    return id;
}

export function selectSession(id) {
    chatState.update((state) => ({ ...state, activeSessionId: id }));
}

export function deleteSession(id) {
    chatState.update((state) => {
        const sessions = state.sessions.filter((s) => s.id !== id);
        const activeSessionId = state.activeSessionId === id ? (sessions[0]?.id ?? null) : state.activeSessionId;
        return { ...state, sessions, activeSessionId };
    });
}

export function clearSessions() {
    chatState.update((state) => ({ ...state, sessions: [], activeSessionId: null }));
}

export function setModel(model) {
    chatState.update((state) => ({ ...state, model }));
}

export function setEffort(effort) {
    chatState.update((state) => ({ ...state, effort }));
}

export function appendMessage(sessionId, message) {
    chatState.update((state) => ({
        ...state,
        sessions: state.sessions.map((s) =>
            s.id === sessionId
                ? {
                      ...s,
                      messages: [...s.messages, message],
                      updatedAt: Date.now(),
                      title: s.messages.length === 0 && message.role === 'user' ? message.text.slice(0, 48) : s.title,
                  }
                : s,
        ),
    }));
}
