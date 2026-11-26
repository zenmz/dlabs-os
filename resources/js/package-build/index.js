import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import path from 'node:path';
import fs from 'node:fs';

/**
 * Shared Vite library configuration preset for DLabsOS packages (plugins & widgets).
 * Builds package frontend into ES module bundle in frontend/dist/main.js (+ cards.js) and frontend/dist/style.css.
 * All shared runtime modules (svelte, @dlabsos/ui, @dlabsos/shared, @dlabsos/kernel, @dlabsos/i18n, @dlabsos/sdk, @lucide/svelte)
 * are marked external and resolved by the browser via the kernel's import map.
 *
 * @param {object} options
 * @returns {import('vite').UserConfig}
 */
export function definePackageConfig(options = {}) {
    const rootDir = options.root || process.cwd();
    const entryPoints = {};

    const mainEntry = path.resolve(rootDir, options.entry || 'frontend/main.js');
    if (fs.existsSync(mainEntry)) {
        entryPoints.main = mainEntry;
    }

    const cardsEntry = path.resolve(rootDir, 'frontend/cards.js');
    if (fs.existsSync(cardsEntry)) {
        entryPoints.cards = cardsEntry;
    }

    return defineConfig({
        plugins: [
            tailwindcss(),
            svelte(options.svelte || {}),
            ...(options.plugins || []),
        ],
        resolve: {
            alias: [
                { find: /^@dlabsos\/kernel\/lib\/.+/, replacement: '@dlabsos/kernel' },
                ...(Array.isArray(options.alias)
                    ? options.alias
                    : Object.entries(options.alias || {}).map(([find, replacement]) => ({ find, replacement }))),
            ],
        },
        build: {
            lib: {
                entry: entryPoints,
                formats: ['es'],
                fileName: (_format, entryName) => `${entryName}.js`,
                cssFileName: 'style',
            },
            outDir: options.outDir || path.resolve(rootDir, 'frontend/dist'),
            emptyOutDir: false,
            rollupOptions: {
                external: [
                    'svelte',
                    /^svelte\/.*/,
                    '@dlabsos/ui',
                    '@dlabsos/shared',
                    '@dlabsos/kernel',
                    '@dlabsos/i18n',
                    '@dlabsos/sdk',
                    '@lucide/svelte',
                    ...(options.external || []),
                ],
                output: {
                    assetFileNames: (assetInfo) => {
                        if (assetInfo.name && assetInfo.name.endsWith('.css')) {
                            return 'style.css';
                        }
                        return '[name].[ext]';
                    },
                },
            },
            ...options.build,
        },
    });
}

export default definePackageConfig;
