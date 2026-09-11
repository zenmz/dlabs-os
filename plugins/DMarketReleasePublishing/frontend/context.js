import { createPluginContext } from '@dlabsos/kernel/lib/createPluginContext.js';

// Konteks bersama plugin DMarketReleasePublishing — hentikan props-drilling ctx/admin
// store lewat tiap level komponen. Dibangun di atas factory shared kernel
// (lihat kernel/lib/createPluginContext.js) supaya tak drift dari salinan manual.
//
// CATATAN: komponen DIALOG (ctx.ui.dialog, mis. ReleaseForm/UnlockSignerDialog) di-mount
// di portal DI LUAR tree ini — getContext tak menjangkaunya. Dialog TETAP terima data
// lewat props.
export const { provide: provideDmarketReleasePublishing, use: useDmarketReleasePublishing } =
    createPluginContext('dmarket-release-publishing');
