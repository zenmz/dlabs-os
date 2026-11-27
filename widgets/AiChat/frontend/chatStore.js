// Chat state persisted per browser via localStorage (not synced to the backend)
import { writable, get } from 'svelte/store';

const STORAGE_KEY = 'workspace.chat.v1';

// activeByScope: the open session per embedded scope; activeSessionId stays the overlay's
const DEFAULT_STATE = { sessions: [], activeSessionId: null, activeByScope: {}, model: null, effort: 'medium' };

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
        // localStorage full or blocked: history just lives in memory for this page
    }
});

function genId() {
    return `s${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
}

/** Stable key of a scope `{provider, ref}`; null for the overlay's unscoped chats. */
export function scopeKey(scope) {
    if (!scope?.provider) return null;
    const ref = scope.ref ?? {};
    return `${scope.provider}:${JSON.stringify(Object.keys(ref).sort().map((k) => [k, ref[k]]))}`;
}

function activeIdFor(state, key) {
    return key === null ? state.activeSessionId : (state.activeByScope?.[key] ?? null);
}

function withActive(state, key, id) {
    return key === null ? { ...state, activeSessionId: id } : { ...state, activeByScope: { ...(state.activeByScope ?? {}), [key]: id } };
}

export function activeSessionIdFor(state, scope = null) {
    return activeIdFor(state, scopeKey(scope));
}

export function createSession(scope = null) {
    const key = scopeKey(scope);
    // reuse an empty active session so repeated "new chat" clicks do not pile up empty ones
    const current = get(chatState);
    const active = current.sessions.find((s) => s.id === activeIdFor(current, key));
    // the overlay may have an empty project chat open from its history; that one keeps its scope
    if (active && active.messages.length === 0 && scopeKey(active.scope) === key) {
        return active.id;
    }

    const id = genId();
    const session = { id, title: '', messages: [], updatedAt: Date.now(), ...(key === null ? {} : { scope }) };
    chatState.update((state) => withActive({ ...state, sessions: [session, ...state.sessions] }, key, id));
    return id;
}

export function selectSession(id, scope = null) {
    chatState.update((state) => withActive(state, scopeKey(scope), id));
}

export function deleteSession(id) {
    chatState.update((state) => {
        const sessions = state.sessions.filter((s) => s.id !== id);
        const activeSessionId = state.activeSessionId === id ? (sessions.find((s) => !s.scope)?.id ?? null) : state.activeSessionId;
        const activeByScope = Object.fromEntries(Object.entries(state.activeByScope ?? {}).filter(([, v]) => v !== id));
        return { ...state, sessions, activeSessionId, activeByScope };
    });
}

/** Clears every chat, or only those of one scope. */
export function clearSessions(scope = null) {
    const key = scopeKey(scope);
    chatState.update((state) => {
        if (key === null) return { ...state, sessions: [], activeSessionId: null, activeByScope: {} };
        const gone = new Set(state.sessions.filter((s) => scopeKey(s.scope) === key).map((s) => s.id));
        const { [key]: _dropped, ...activeByScope } = state.activeByScope ?? {};
        return {
            ...state,
            sessions: state.sessions.filter((s) => !gone.has(s.id)),
            activeSessionId: gone.has(state.activeSessionId) ? null : state.activeSessionId,
            activeByScope,
        };
    });
}

export function setModel(model) {
    chatState.update((state) => ({ ...state, model }));
}

export function setEffort(effort) {
    chatState.update((state) => ({ ...state, effort }));
}

/** Marks the session as waiting for a turn that aichatd runs on its own (`turnId` null clears it). */
export function setPendingTurn(sessionId, turnId) {
    chatState.update((state) => ({
        ...state,
        sessions: state.sessions.map((s) => (s.id === sessionId ? { ...s, pendingTurn: turnId ?? undefined } : s)),
    }));
}

/** Appends the turn's answer once, also when two panels waited on the same turn; false when it was already added. */
export function completeTurn(sessionId, turnId, message) {
    let added = false;
    chatState.update((state) => ({
        ...state,
        sessions: state.sessions.map((s) => {
            if (s.id !== sessionId || s.pendingTurn !== turnId) return s;
            added = true;
            return { ...s, pendingTurn: undefined, messages: [...s.messages, message], updatedAt: Date.now() };
        }),
    }));
    return added;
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
