import { mount, unmount } from 'svelte';
import AiChat from './AiChat.svelte';
import AgentsWindow from './agents/AgentsWindow.svelte';

export const surfaces = [
    { id: 'panel', kind: 'overlay', order: 1 },
    { id: 'assistant', kind: 'embed', provides: 'assistant' },
    { id: 'ai-chat-agents', kind: 'window' },
];

const COMPONENTS = { panel: AiChat, assistant: AiChat, 'ai-chat-agents': AgentsWindow };

// embeds are keyed by their host element: several windows can each hold one
const instances = new Map();

export function mountSurface(surfaceId, container, ctx) {
    const Component = COMPONENTS[surfaceId];
    if (!Component) {
        throw new Error(`Surface "${surfaceId}" is unknown to the ai-chat widget`);
    }
    const props = surfaceId === 'assistant'
        ? { ctx, embedded: true, scope: ctx.args?.scope ?? null, focus: ctx.args?.focus ?? null, onTurnEnd: ctx.args?.onTurnEnd ?? null }
        : { ctx };
    instances.set(surfaceId === 'assistant' ? container : surfaceId, mount(Component, { target: container, props }));
}

export function unmountSurface(surfaceId, container) {
    const key = surfaceId === 'assistant' ? container : surfaceId;
    const instance = instances.get(key);
    if (instance) {
        unmount(instance);
        instances.delete(key);
    }
}
