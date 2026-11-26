#!/usr/bin/env node
import { build } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { existsSync, readdirSync, rmSync } from 'node:fs';
import path from 'node:path';

const rootDir = path.resolve(import.meta.dirname, '..');

const IMPORT_MAP_EXTERNALS = new Set([
    'svelte',
    'svelte/store',
    'svelte/animate',
    'svelte/transition',
    'svelte/easing',
    'svelte/internal/client',
    'svelte/internal/disclose-version',
    'svelte/internal/flags/legacy',
    'svelte/internal/init-operations',
    '@dlabsos/ui',
    '@dlabsos/shared',
    '@dlabsos/kernel',
    '@dlabsos/i18n',
    '@dlabsos/sdk',
    '@lucide/svelte',
]);

function isExternal(id) {
    return IMPORT_MAP_EXTERNALS.has(id);
}

function resolvePackageDirs(args) {
    if (args.includes('--all')) {
        const dirs = [];
        for (const kind of ['plugins', 'widgets']) {
            const base = path.join(rootDir, kind);
            if (!existsSync(base)) continue;
            for (const entry of readdirSync(base, { withFileTypes: true })) {
                if (!entry.isDirectory()) continue;
                const pkgDir = path.join(base, entry.name);
                if (existsSync(path.join(pkgDir, 'manifest.json')) && existsSync(path.join(pkgDir, 'frontend/main.js'))) {
                    dirs.push(pkgDir);
                }
            }
        }
        return dirs.sort();
    }
    return args.filter((a) => !a.startsWith('-')).map((a) => path.resolve(process.cwd(), a));
}

async function buildPackage(pkgDir) {
    const mainEntry = path.join(pkgDir, 'frontend/main.js');
    const cardsEntry = path.join(pkgDir, 'frontend/cards.js');
    const entries = {};
    if (existsSync(mainEntry)) {
        entries.main = mainEntry;
    }
    if (existsSync(cardsEntry)) {
        entries.cards = cardsEntry;
    }
    if (Object.keys(entries).length === 0) {
        console.log(`Skipping ${pkgDir} (no frontend/main.js or frontend/cards.js)`);
        return;
    }

    const outDir = path.join(pkgDir, 'frontend/dist');
    rmSync(outDir, { recursive: true, force: true });

    await build({
        root: rootDir,
        configFile: false,
        base: './',
        publicDir: false,
        logLevel: 'warn',
        plugins: [tailwindcss(), svelte()],
        resolve: {
            alias: {
                '@dlabsos/ui': path.resolve(rootDir, 'resources/js/kernel/components/ui'),
                '@dlabsos/shared': path.resolve(rootDir, 'resources/js/kernel/components'),
                '@dlabsos/kernel': path.resolve(rootDir, 'resources/js/kernel'),
                '@dlabsos/i18n': path.resolve(rootDir, 'resources/js/kernel/lib/i18n'),
                '@dlabsos/sdk': path.resolve(rootDir, 'resources/js/sdk'),
            },
        },
        build: {
            outDir,
            emptyOutDir: true,
            cssCodeSplit: false,
            minify: true,
            sourcemap: false,
            lib: {
                entry: entries,
                formats: ['es'],
                fileName: (_format, entryName) => `${entryName}.js`,
            },
            rollupOptions: {
                external: isExternal,
                output: {
                    chunkFileNames: 'chunks/[name]-[hash].js',
                    assetFileNames: (assetInfo) => {
                        const names = assetInfo.names ?? (assetInfo.name ? [assetInfo.name] : []);
                        if (names.some((n) => n.endsWith('.css'))) {
                            return 'style.css';
                        }
                        return 'assets/[name]-[hash][extname]';
                    },
                },
            },
        },
    });

    console.log(`Built ${path.relative(rootDir, pkgDir) || pkgDir}/frontend/dist`);
}

const args = process.argv.slice(2);
const targets = resolvePackageDirs(args);
if (targets.length === 0) {
    console.error('Usage: node scripts/build-package-frontend.mjs <package_dir>... | --all');
    process.exit(1);
}

for (const dir of targets) {
    await buildPackage(dir);
}
