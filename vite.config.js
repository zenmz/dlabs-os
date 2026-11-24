import { defineConfig } from 'vite';
import laravel from 'laravel-vite-plugin';
import { bunny } from 'laravel-vite-plugin/fonts';
import tailwindcss from '@tailwindcss/vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { globSync } from 'fs';
import path from 'node:path';

// Each plugin has its own entry (plugins/{Name}/frontend/main.js) so Vite splits it into a lazy chunk.
// globSync yields backslash paths on Windows, and Vite keys the manifest by this literal.
const pluginEntries = globSync('plugins/*/frontend/main.js').map((p) => p.split(path.sep).join('/'));

// Shared modules emitted as stable ES modules for prebuilt package frontends
const sharedEntries = [
    'resources/js/kernel/shared/svelte.js',
    'resources/js/kernel/shared/svelte-store.js',
    'resources/js/kernel/shared/svelte-internal-client.js',
    'resources/js/kernel/shared/svelte-internal-disclose-version.js',
    'resources/js/kernel/shared/svelte-internal-flags-legacy.js',
    'resources/js/kernel/shared/ui.js',
    'resources/js/kernel/shared/shared.js',
    'resources/js/kernel/shared/kernel.js',
    'resources/js/kernel/shared/i18n.js',
    'resources/js/kernel/shared/lucide.js',
];

export default defineConfig({
    plugins: [
        laravel({
            input: [
                'resources/css/app.css',
                'resources/js/kernel/desktop/main.js',
                ...pluginEntries,
                ...sharedEntries,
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
            // Stable platform contract: packages are packed as source and recompiled on the
            // target host, so these aliases must exist on every host.
            // See docs/00-reference/50-workspace/30-design-system.md.
            '@dlabsos/ui': path.resolve(import.meta.dirname, 'resources/js/kernel/components/ui'),
            '@dlabsos/shared': path.resolve(import.meta.dirname, 'resources/js/kernel/components'),
            // Packages live outside resources/ and must not know where the kernel sits.
            '@dlabsos/kernel': path.resolve(import.meta.dirname, 'resources/js/kernel'),
            // i18n runtime; packages use `ctx.t`/`ctx.i18n`, non-Svelte stores can import it directly.
            '@dlabsos/i18n': path.resolve(import.meta.dirname, 'resources/js/kernel/lib/i18n'),
        },
    },
    server: {
        watch: {
            ignored: ['**/storage/framework/views/**'],
        },
    },
});
