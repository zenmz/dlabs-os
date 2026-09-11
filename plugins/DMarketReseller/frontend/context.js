import { createPluginContext } from '@dlabsos/kernel/lib/createPluginContext.js';

// Konteks bersama plugin DMarketReseller — hentikan props-drilling ctx/reseller
// store lewat tiap level komponen (pola sama dmarket-admin/context.js).
// App.svelte menyediakannya sekali; komponen di dalam tree ambil lewat
// useDmarketReseller().
//
// CATATAN: komponen DIALOG (ctx.ui.dialog) di-mount di portal DI LUAR tree ini —
// getContext tak menjangkaunya. Dialog TETAP terima data lewat props.
export const { provide: provideDmarketReseller, use: useDmarketReseller } = createPluginContext('dmarket-reseller');
