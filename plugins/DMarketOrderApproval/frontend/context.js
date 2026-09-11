import { getContext, setContext } from 'svelte';

// Konteks bersama plugin DMarketOrderApproval — hentikan props-drilling ctx/admin
// store lewat tiap level komponen (pola sama dchat/context.js). App.svelte
// menyediakannya sekali; komponen di dalam tree ambil lewat useDmarketOrderApproval().
//
// CATATAN: komponen DIALOG (ctx.ui.dialog, mis. UnlockSignerDialog) di-mount di portal
// DI LUAR tree ini — getContext tak menjangkaunya. Dialog TETAP terima data lewat props.
const KEY = Symbol('dmarket-order-approval');

export function provideDmarketOrderApproval(value) {
    setContext(KEY, value);
}

export function useDmarketOrderApproval() {
    const c = getContext(KEY);
    if (!c) {
        throw new Error('useDmarketOrderApproval() dipanggil di luar <App> DMarketOrderApproval (atau di dalam dialog portal — pakai props di sana).');
    }
    return c;
}
