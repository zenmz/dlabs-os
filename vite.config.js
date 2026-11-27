import { defineConfig } from 'vite';
import tailwindcss from '@tailwindcss/vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { globSync, mkdirSync, writeFileSync, unlinkSync } from 'node:fs';
import path from 'node:path';

// i18n catalogs are registered once into a module-level registry, so hot-swapping a lang JSON would leave the old strings in place.
const reloadOnCatalogChange = {
    name: 'dlabsos-catalog-reload',
    handleHotUpdate({ file, server }) {
        if (!/[\\/]lang[\\/][^\\/]+\.json$/.test(file)) return;
        server.ws.send({ type: 'full-reload' });
        return [];
    },
};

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
    'resources/js/kernel/shared/svelte-internal-init-operations.js',
    'resources/js/kernel/shared/ui.js',
    'resources/js/kernel/shared/shared.js',
    'resources/js/kernel/shared/kernel.js',
    'resources/js/kernel/shared/i18n.js',
    'resources/js/kernel/shared/lucide.js',
    'resources/js/sdk/index.js',
];

/**
 * Emits public/hot during development server runs so dlabs-http shell can inject Vite dev client.
 */
function hotFilePlugin() {
    return {
        name: 'dlabs-hot-file',
        configureServer(server) {
            server.httpServer?.once('listening', () => {
                const address = server.httpServer?.address();
                const host = typeof address === 'object' && address ? address.address : 'localhost';
                const port = typeof address === 'object' && address ? address.port : 5173;
                const formattedHost = host === '::' || host === '0.0.0.0' ? 'localhost' : host;
                const url = `http://${formattedHost}:${port}`;
                mkdirSync('public', { recursive: true });
                writeFileSync('public/hot', url);
            });

            const cleanup = () => {
                try {
                    unlinkSync('public/hot');
                } catch {
                    // Ignore missing hot file
                }
            };

            process.on('exit', cleanup);
            process.on('SIGINT', () => {
                cleanup();
                process.exit();
            });
            process.on('SIGTERM', () => {
                cleanup();
                process.exit();
            });
        },
    };
}

// Built assets are served under /build/; without this, lazy-chunk CSS preloads request /assets/* and 404.
export default defineConfig(({ command }) => ({
    base: command === 'build' ? '/build/' : '/',
    plugins: [
        hotFilePlugin(),
        tailwindcss(),
        svelte(),
        reloadOnCatalogChange,
    ],
    build: {
        outDir: 'public/build',
        emptyOutDir: true,
        manifest: 'manifest.json',
        rollupOptions: {
            // Package frontends import named bindings from these shims; without this, rolldown treeshakes the re-exports.
            preserveEntrySignatures: 'strict',
            input: [
                'resources/css/app.css',
                'resources/js/kernel/desktop/main.js',
                ...pluginEntries,
                ...sharedEntries,
                'resources/assets/logo-light.png',
                'resources/assets/logo-dark.png',
            ],
        },
    },
    resolve: {
        alias: {
            // Stable platform contract: packages are packed as source and recompiled on the
            // target host, so these aliases must exist on every host.
            '@dlabsos/ui': path.resolve(import.meta.dirname, 'resources/js/kernel/components/ui'),
            '@dlabsos/shared': path.resolve(import.meta.dirname, 'resources/js/kernel/components'),
            // Packages live outside resources/ and must not know where the kernel sits.
            '@dlabsos/kernel': path.resolve(import.meta.dirname, 'resources/js/kernel'),
            // i18n runtime; packages use `ctx.t`/`ctx.i18n`, non-Svelte stores can import it directly.
            '@dlabsos/i18n': path.resolve(import.meta.dirname, 'resources/js/kernel/lib/i18n'),
            // Public package API; docs/00-reference/50-workspace/05-sdk.md.
            '@dlabsos/sdk': path.resolve(import.meta.dirname, 'resources/js/sdk'),
        },
    },
}));
