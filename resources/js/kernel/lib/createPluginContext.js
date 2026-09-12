import { getContext, setContext } from 'svelte';

// Factory context Svelte generik ala dchat/context.js & dmarket-*/context.js
// (Symbol key + provide/use + guard error). Sebelumnya tiap plugin dmarket-*
// (ops, governance, catalog, dst) menyalin file context.js ini
// manual dgn isi identik kecuali nama — sekarang satu factory dipakai semua
// supaya tak drift. Plugin lama tak diubah di sini (lihat batch UI lanjutan);
// plugin baru/di-refactor tinggal:
//
//   import { createPluginContext } from '../../../kernel/lib/createPluginContext.js';
//   const { provide: provideDmarketOps, use: useDmarketOps } = createPluginContext('dmarket-ops');
//
// CATATAN: komponen DIALOG (mis. ctx.ui.dialog) di-mount di portal DI LUAR
// tree App.svelte — getContext tak menjangkaunya. Dialog tetap wajib terima
// data lewat props (lihat kernel/components/keyvault/UnlockSignerDialog.svelte).
export function createPluginContext(name) {
    const KEY = Symbol(name);

    function provide(value) {
        setContext(KEY, value);
    }

    function use() {
        const value = getContext(KEY);
        if (!value) {
            throw new Error(`Context '${name}' dipanggil di luar provider-nya (atau di dalam dialog portal — pakai props di sana).`);
        }
        return value;
    }

    return { provide, use };
}
