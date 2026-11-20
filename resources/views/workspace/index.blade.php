<!DOCTYPE html>
<html lang="{{ app()->getLocale() }}">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>DLabsOS</title>
    {{-- iD mark favicon (from dlabs.id); ?v= busts the old empty favicon cache. --}}
    <link rel="icon" href="/favicon.ico?v=2026071901" sizes="48x48" type="image/x-icon">
    <link rel="apple-touch-icon" href="/favicon.ico?v=2026071901">
    @vite(['resources/css/app.css', 'resources/js/kernel/desktop/main.js'])
</head>
<body class="desktop-body">
    {{-- Boot state (lock/onboarding) is inlined so the render gate knows it before any fetch, avoiding a desktop flash behind the lock. --}}
    <script>window.__DLABS_BOOT__ = @json($boot);</script>
    <div id="desktop"></div>
</body>
</html>
