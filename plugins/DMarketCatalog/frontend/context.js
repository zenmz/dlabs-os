import { getContext, setContext } from 'svelte';

// Konteks bersama plugin DMarketCatalog — hentikan props-drilling ctx/admin
// store lewat tiap level komponen (pola sama dchat/context.js). App.svelte
// menyediakannya sekali; komponen di dalam tree ambil lewat useDmarketCatalog().
//
// CATATAN: komponen DIALOG (ctx.ui.dialog, mis. ProductForm) di-mount di portal
// DI LUAR tree ini — getContext tak menjangkaunya. Dialog TETAP terima data lewat props.
const KEY = Symbol('dmarket-catalog');

export function provideDmarketCatalog(value) {
    setContext(KEY, value);
}

export function useDmarketCatalog() {
    const c = getContext(KEY);
    if (!c) {
        throw new Error('useDmarketCatalog() dipanggil di luar <App> DMarketCatalog (atau di dalam dialog portal — pakai props di sana).');
    }
    return c;
}
