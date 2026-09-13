import { mount, unmount } from 'svelte';
import OfferCard from './OfferCard.svelte';
import SendPackageAction from './SendPackageAction.svelte';

// Paket ini headless: tak ada window sendiri. Yang diekspor cuma potongan UI yang
// dipinjamkan ke permukaan lain lewat kontrak kartu kernel (cardLoader.js).
const instances = new WeakMap();

function pasang(Component, container, props) {
    instances.set(container, mount(Component, { target: container, props }));
}

function bongkar(container) {
    const instance = instances.get(container);
    if (!instance) return;
    instances.delete(container);
    unmount(instance);
}

export function mountCard(container, ctx, { ref }) {
    pasang(OfferCard, container, { ctx, jobId: ref });
}

export function unmountCard(container) {
    bongkar(container);
}

export function mountThreadAction(container, ctx, { peerEndpointId }) {
    pasang(SendPackageAction, container, { ctx, peerEndpointId });
}

export function unmountThreadAction(container) {
    bongkar(container);
}
