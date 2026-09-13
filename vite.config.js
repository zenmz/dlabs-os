import { defineConfig } from 'vite';
import laravel from 'laravel-vite-plugin';
import { bunny } from 'laravel-vite-plugin/fonts';
import tailwindcss from '@tailwindcss/vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { globSync } from 'fs';
import path from 'node:path';

// Tiap plugin workspace punya entry Svelte sendiri di plugins/{Nama}/frontend/main.js
// supaya Vite men-split masing-masing jadi chunk terpisah (lazy-loaded per window).
// globSync yields backslash paths on Windows, and Vite keys the manifest by this literal.
const pluginEntries = globSync('plugins/*/frontend/main.js').map((p) => p.split(path.sep).join('/'));

export default defineConfig({
    plugins: [
        laravel({
            input: [
                'resources/css/app.css',
                'resources/js/kernel/desktop/main.js',
                ...pluginEntries,
                'resources/assets/logo-light.png',
                'resources/assets/logo-dark.png',
            ],
            refresh: true,
            fonts: [
                bunny('Instrument Sans', {
                    weights: [400, 500, 600],
                }),
                bunny('JetBrains Mono', {
                    weights: [400, 500, 600],
                }),
            ],
        }),
        tailwindcss(),
        svelte(),
    ],
    resolve: {
        alias: {
            // Design system bawaan DLabsOS — kontrak platform yang stabil lintas
            // instalasi (plugin/widget di-pack sebagai source lalu di-compile ulang
            // oleh host tujuan, jadi alias ini WAJIB ada di tiap host). Lihat
            // docs/00-reference/50-workspace/30-design-system.md.
            '@dlabsos/ui': path.resolve(import.meta.dirname, 'resources/js/kernel/components/ui'),
            '@dlabsos/shared': path.resolve(import.meta.dirname, 'resources/js/kernel/components'),
            // Paket tinggal di luar resources/ sejak tiap plugin/widget jadi satu folder,
            // jadi jalur relatif ke kernel tak lagi mungkin — dan paket yang bisa dipindah
            // memang tak boleh tahu di mana kernel duduk.
            '@dlabsos/kernel': path.resolve(import.meta.dirname, 'resources/js/kernel'),
            // Runtime i18n — dipakai plugin/widget lewat `ctx.t`/`ctx.i18n`, tapi
            // juga bisa diimpor langsung (mis. store non-Svelte) tanpa jalur relatif.
            '@dlabsos/i18n': path.resolve(import.meta.dirname, 'resources/js/kernel/lib/i18n'),
        },
    },
    server: {
        watch: {
            ignored: ['**/storage/framework/views/**'],
        },
    },
});
