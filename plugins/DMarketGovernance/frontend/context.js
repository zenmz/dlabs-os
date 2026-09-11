import { getContext, setContext } from 'svelte';

// Konteks bersama plugin DMarketGovernance — hentikan props-drilling ctx/admin
// store lewat tiap level komponen (pola sama dchat/context.js). App.svelte
// menyediakannya sekali; komponen di dalam tree ambil lewat useDmarketGovernance().
//
// CATATAN: komponen DIALOG (ctx.ui.dialog, mis. ProposalForm) di-mount di portal
// DI LUAR tree ini — getContext tak menjangkaunya. Dialog TETAP terima data lewat props.
const KEY = Symbol('dmarket-governance');

export function provideDmarketGovernance(value) {
    setContext(KEY, value);
}

export function useDmarketGovernance() {
    const c = getContext(KEY);
    if (!c) {
        throw new Error('useDmarketGovernance() dipanggil di luar <App> DMarketGovernance (atau di dalam dialog portal — pakai props di sana).');
    }
    return c;
}
