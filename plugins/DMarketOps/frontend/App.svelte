<!--
  DMarketOps — shell. Sidebar 2 menu: "Antrean" (RequestQueue.svelte, Fase 2 —
  tinjau + terbitkan; landing default) dan "Ajukan" (RequestForm.svelte, Fase 1
  — simpan request, tanpa crypto). Lihat README.md plugin ini soal kenapa 2
  fase terpisah (disiapkan utk P2P menggantikan Fase 1 nanti, Fase 2 tak
  berubah). StatusBar di dasar window (pola dmarket-catalog) menampilkan
  kesiapan node + jumlah request — GET status sudah ada di backend, sebelumnya
  tak pernah dikonsumsi UI.
-->
<script>
    import { onMount } from 'svelte';
    import ListChecks from '@lucide/svelte/icons/list-checks';
    import FilePlus from '@lucide/svelte/icons/file-plus';
    import { Split, Sidebar, Content, NavItem } from '@dlabsos/ui';
    import { createOpsStore } from './store/ops.svelte.js';
    import { provideDmarketOps } from './context.js';
    import RequestForm from './components/RequestForm.svelte';
    import RequestQueue from './components/RequestQueue.svelte';

    // $props() (bukan `export let`) — file ini pakai $state di bawah, Svelte 5
    // tak izinkan campur `export let` dgn rune apa pun di file yang sama. `ctx`
    // tak pernah berubah selama hidup instance plugin ini (diisi sekali oleh
    // main.js saat mount) — dibaca sekali di sini utk bikin store, sama seperti
    // pola `export let ctx` lama. Compiler tetap kasih saran "captures initial
    // value" (svelte-legacy-store-ok: ctx statis per mount, dipakai persis
    // seperti export let versi lama), aman diabaikan.
    let { ctx } = $props();

    const ops = createOpsStore({ toast: (m) => ctx?.ui?.toast?.(m), apiBase: ctx.apiBase });
    provideDmarketOps({ ctx, ops });

    const SECTIONS = [
        { key: 'queue', label: 'Antrean', icon: ListChecks },
        { key: 'form', label: 'Ajukan', icon: FilePlus },
    ];

    let active = $state('queue');
    let prefill = $state(null);

    // Pemisah kiri/kanan lewat `left`/`right` di kontrak setStatus, bukan spacer
    // flex buatan sendiri.
    $effect(() => {
        ctx.window.setStatus({
            state: ops.status.bootstrapped ? 'done' : 'idle',
            left: [
                { text: ops.status.bootstrapped ? 'node siap' : 'root policy belum ada', tone: 'muted' },
                ops.status.insecure_mode_enabled && { text: '· insecure UI bootstrap aktif', tone: 'muted' },
            ],
            right: [{ text: `${ops.requests.length} request`, tone: 'muted' }],
        });
    });

    onMount(() => {
        ops.loadStatus();
    });

    function goAjukan(request = null) {
        prefill = request;
        active = 'form';
    }

    // Navigasi lewat sidebar SELALU berarti "mulai bersih" — beda dari
    // goAjukan(request) yang dipanggil eksplisit dari "Ajukan Ulang". Tanpa
    // reset ini, klik sidebar Antrean -> Ajukan sesudah retry membawa balik
    // prefill request lama walau usernya cuma mau formulir kosong.
    function selectSection(key) {
        active = key;
        prefill = null;
    }
</script>

<Split>
    <Sidebar key="dmarket-ops">
        {#each SECTIONS as s (s.key)}
            <NavItem
                icon={s.icon}
                label={s.key === 'queue' && ops.requests.length ? `${s.label}  ${ops.requests.length}` : s.label}
                active={active === s.key}
                on:click={() => selectSection(s.key)}
            />
        {/each}
    </Sidebar>

    <Content>
        {#if active === 'form'}
            <RequestForm {prefill} onCreated={() => { prefill = null; active = 'queue'; }} />
        {:else}
            <RequestQueue onAjukan={goAjukan} />
        {/if}
    </Content>
</Split>
