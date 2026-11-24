<!DOCTYPE html>
<html lang="{{ app()->getLocale() }}">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>DLabsOS</title>
    {{-- iD mark favicon (from dlabs.id); ?v= busts the old empty favicon cache. --}}
    <link rel="icon" href="/favicon.ico?v=2026071901" sizes="48x48" type="image/x-icon">
    <link rel="apple-touch-icon" href="/favicon.ico?v=2026071901">
    @php
        $manifestPath = public_path('build/manifest.json');
        $hotPath = public_path('hot');
        $importMap = [];
        if (file_exists($hotPath)) {
            $hot = rtrim(file_get_contents($hotPath));
            $importMap = [
                'svelte' => "$hot/resources/js/kernel/shared/svelte.js",
                'svelte/store' => "$hot/resources/js/kernel/shared/svelte-store.js",
                'svelte/internal/client' => "$hot/resources/js/kernel/shared/svelte-internal-client.js",
                'svelte/internal/disclose-version' => "$hot/resources/js/kernel/shared/svelte-internal-disclose-version.js",
                'svelte/internal/flags/legacy' => "$hot/resources/js/kernel/shared/svelte-internal-flags-legacy.js",
                'svelte/animate' => "$hot/resources/js/kernel/shared/svelte.js",
                'svelte/transition' => "$hot/resources/js/kernel/shared/svelte.js",
                'svelte/easing' => "$hot/resources/js/kernel/shared/svelte.js",
                '@dlabsos/ui' => "$hot/resources/js/kernel/shared/ui.js",
                '@dlabsos/shared' => "$hot/resources/js/kernel/shared/shared.js",
                '@dlabsos/kernel' => "$hot/resources/js/kernel/shared/kernel.js",
                '@dlabsos/i18n' => "$hot/resources/js/kernel/shared/i18n.js",
                '@lucide/svelte' => "$hot/resources/js/kernel/shared/lucide.js",
            ];
        } elseif (file_exists($manifestPath)) {
            $manifest = json_decode(file_get_contents($manifestPath), true) ?? [];
            $getFile = fn($key) => isset($manifest[$key]['file']) ? '/build/' . $manifest[$key]['file'] : null;
            $svelte = $getFile('resources/js/kernel/shared/svelte.js');
            $importMap = array_filter([
                'svelte' => $svelte,
                'svelte/store' => $getFile('resources/js/kernel/shared/svelte-store.js') ?? $svelte,
                'svelte/internal/client' => $getFile('resources/js/kernel/shared/svelte-internal-client.js') ?? $svelte,
                'svelte/internal/disclose-version' => $getFile('resources/js/kernel/shared/svelte-internal-disclose-version.js') ?? $svelte,
                'svelte/internal/flags/legacy' => $getFile('resources/js/kernel/shared/svelte-internal-flags-legacy.js') ?? $svelte,
                'svelte/animate' => $svelte,
                'svelte/transition' => $svelte,
                'svelte/easing' => $svelte,
                '@dlabsos/ui' => $getFile('resources/js/kernel/shared/ui.js'),
                '@dlabsos/shared' => $getFile('resources/js/kernel/shared/shared.js'),
                '@dlabsos/kernel' => $getFile('resources/js/kernel/shared/kernel.js'),
                '@dlabsos/i18n' => $getFile('resources/js/kernel/shared/i18n.js'),
                '@lucide/svelte' => $getFile('resources/js/kernel/shared/lucide.js'),
            ]);
        }
    @endphp
    @if (!empty($importMap))
        <script type="importmap">@json(['imports' => $importMap])</script>
    @endif
    @vite(['resources/css/app.css', 'resources/js/kernel/desktop/main.js'])
</head>
<body class="desktop-body">
    {{-- Boot state (lock/onboarding) is inlined so the render gate knows it before any fetch, avoiding a desktop flash behind the lock. --}}
    <script>window.__DLABS_BOOT__ = @json($boot);</script>
    <div id="desktop"></div>
</body>
</html>
