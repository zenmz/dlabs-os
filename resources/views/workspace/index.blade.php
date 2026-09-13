<!DOCTYPE html>
<html lang="{{ app()->getLocale() }}">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>DLabsOS</title>
    {{-- Favicon mark iD (dari dlabs.id). ?v= untuk bust cache favicon lama yang kosong. --}}
    <link rel="icon" href="/favicon.ico?v=2026071901" sizes="48x48" type="image/x-icon">
    <link rel="apple-touch-icon" href="/favicon.ico?v=2026071901">
    @vite(['resources/css/app.css', 'resources/js/kernel/desktop/main.js'])
</head>
<body class="desktop-body">
    {{-- Boot state (lock/onboarding) di-inline supaya gerbang render tahu kondisi
         sebelum Svelte fetch apa pun — hindari flash desktop di belakang lock. --}}
    <script>window.__DLABS_BOOT__ = @json($boot);</script>
    <div id="desktop"></div>
</body>
</html>
