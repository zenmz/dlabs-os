import { createPluginContext } from '@dlabsos/kernel/lib/createPluginContext.js';

// Konteks bersama plugin DMarket (Buyer) — hentikan props/event-drilling
// ctx/store lewat tiap level komponen (pola sama dmarket-reseller/context.js).
// App.svelte menyediakannya sekali; komponen di dalam tree ambil lewat
// useDmarket(). Dialog (ctx.ui.dialog) tetap terima data lewat props (portal
// di luar tree ini, getContext tak menjangkaunya).
export const { provide: provideDmarket, use: useDmarket } = createPluginContext('dmarket');
