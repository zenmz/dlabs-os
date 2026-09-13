import { getContext, setContext } from 'svelte';

// Konteks bersama DChat — hentikan props-drilling store/svc/ctx lewat tiap level komponen.
// App.svelte menyediakannya sekali (provideDchat); komponen di dalam tree ambil lewat useDchat().
//
// CATATAN: komponen DIALOG (ctx.ui.dialog) di-mount di portal DI LUAR tree ini — getContext tak
// menjangkaunya. Dialog TETAP terima data lewat props (lihat komponen *Dialog.svelte).
const KEY = Symbol('dchat');

export function provideDchat(value) {
    setContext(KEY, value);
}

export function useDchat() {
    const c = getContext(KEY);
    if (!c) {
        throw new Error('useDchat() dipanggil di luar <App> DChat (atau di dalam dialog portal — pakai props di sana).');
    }
    return c;
}
