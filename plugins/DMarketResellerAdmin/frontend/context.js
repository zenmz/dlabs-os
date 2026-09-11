import { createPluginContext } from '@dlabsos/kernel/lib/createPluginContext.js';

// Konteks bersama plugin DMarketResellerAdmin — hentikan props-drilling ctx/admin
// store lewat tiap level komponen (pola sama dchat/context.js). App.svelte
// menyediakannya sekali; komponen di dalam tree ambil lewat useDmarketResellerAdmin().
//
// CATATAN: komponen DIALOG (ctx.ui.dialog, mis. RevokeCertDialog) di-mount
// di portal DI LUAR tree ini — getContext tak menjangkaunya. Dialog TETAP terima data
// lewat props.
export const { provide: provideDmarketResellerAdmin, use: useDmarketResellerAdmin } = createPluginContext('dmarket-reseller-admin');
