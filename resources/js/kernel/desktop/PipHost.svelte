<script>
    // PipHost — presenter desktop-level utk PiP mengambang (lihat pipStore.js). Chrome
    // (posisi default, drag, tombol sembunyikan) digenerikkan DI SINI, plugin cuma
    // suplai `component`+`props` sbg konten (mirror DialogHost: core pegang backdrop/
    // drag/posisi, plugin isi body). Tombol ✕ di sini cuma SEMBUNYIKAN tampilan PiP —
    // bukan mengakhiri apa pun yang dikandungnya (mis. call TETAP jalan); aksi
    // "benar-benar mengakhiri" (mis. hang-up) hidup di dalam komponen milik plugin.
    import { Icon } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';
    import { pips, pipFor } from './pipStore.js';
    import { clampToBounds } from '../lib/placement.js';

    let positions = {}; // windowId -> {x, y}, default pojok kanan-bawah bertumpuk
    let drag = null; // {windowId, startX, startY, origX, origY}

    // Ukuran kotak PiP: lebar dikunci CSS (.dlabsos-pip{width:240px}), tinggi
    // tergantung isi plugin — 160 dipakai sebagai perkiraan yang cukup untuk
    // menahannya di layar (dipakai juga oleh defaultPos sejak awal).
    const PIP_W = 240;
    const PIP_H = 160;

    function defaultPos(n) {
        return { x: window.innerWidth - PIP_W - 16, y: window.innerHeight - PIP_H - 16 - n * 24 };
    }

    function fit(pos) {
        return clampToBounds({
            ...pos,
            width: PIP_W,
            height: PIP_H,
            bounds: { w: window.innerWidth, h: window.innerHeight },
        });
    }

    // PiP `position:fixed` dan default-nya menempel pojok kanan-bawah — jendela
    // yang dikecilkan meninggalkannya di luar layar tanpa cara memanggilnya
    // kembali (tombol sembunyikan-nya ikut hilang). Posisinya dijepit ulang tiap
    // viewport berubah.
    function refit() {
        const next = {};
        for (const [id, pos] of Object.entries(positions)) next[id] = fit(pos);
        positions = next;
    }

    // Sinkron `positions` dgn `$pips` aktif tiap kali daftar berubah — REASSIGN penuh
    // (bukan mutasi nested member) supaya (a) TEMPLATE yang baca `positions[id]`
    // langsung pasti ter-invalidate (mutasi nested lewat panggilan fungsi di template
    // TIDAK terlacak Svelte legacy — beda dari DialogHost yang baca objeknya langsung),
    // dan (b) entri window yang pip-nya sudah hilang (hide/window ditutup) ikut dibuang
    // — cegah kebocoran + offset stacking (n = jumlah entri) makin menjauh tiap sesi.
    $: {
        const next = {};
        $pips.forEach((p, i) => { next[p.windowId] = positions[p.windowId] ?? defaultPos(i); });
        positions = next;
    }

    function startDrag(e, windowId) {
        const pos = positions[windowId];
        drag = { windowId, startX: e.clientX, startY: e.clientY, origX: pos.x, origY: pos.y };
        window.addEventListener('pointermove', onDrag);
        window.addEventListener('pointerup', stopDrag);
    }
    function onDrag(e) {
        if (!drag) return;
        positions = {
            ...positions,
            [drag.windowId]: fit({
                x: drag.origX + (e.clientX - drag.startX),
                y: drag.origY + (e.clientY - drag.startY),
            }),
        };
    }
    function stopDrag() {
        drag = null;
        window.removeEventListener('pointermove', onDrag);
        window.removeEventListener('pointerup', stopDrag);
    }
</script>

<svelte:window on:resize={refit} />

{#each $pips as entry (entry.windowId)}
    {@const pos = positions[entry.windowId]}
    {#if pos}
    <div class="dlabsos-pip" style="left:{pos.x}px; top:{pos.y}px;">
        <div class="dlabsos-pip-grip" on:pointerdown={(e) => startDrag(e, entry.windowId)}>
            <Icon name="grip-horizontal" size={12} />
            <!-- Sembunyikan murni, TIDAK mengakhiri konten (call dsb tetap jalan). Belum
                 ada cara re-summon selain balik fokus ke window lalu blur lagi — batasan
                 dikenal, lihat catatan di view.svelte.js (createViewStore) plugin DChat. -->
            <button
                class="dlabsos-pip-close"
                type="button"
                title={$t('dockMenu.hide')}
                aria-label={$t('dockMenu.hide')}
                on:click={() => pipFor(entry.windowId).hide()}
            >
                <Icon name="x" size={12} />
            </button>
        </div>
        <div class="dlabsos-pip-body">
            <svelte:component this={entry.component} {...entry.props} />
        </div>
    </div>
    {/if}
{/each}

<style>
    .dlabsos-pip {
        position: fixed;
        z-index: 800;
        width: 240px;
        border-radius: var(--dlabsos-radius-lg, 10px);
        overflow: hidden;
        box-shadow: 0 8px 28px rgb(0 0 0 / 0.35);
        background: var(--dlabsos-surface, #1c1c1e);
    }
    .dlabsos-pip-grip {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 0.2rem 0.35rem;
        cursor: grab;
        touch-action: none;
        color: var(--dlabsos-text-muted);
        background: rgb(0 0 0 / 0.25);
    }
    .dlabsos-pip-grip:active { cursor: grabbing; }
    .dlabsos-pip-close {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        border: none;
        background: transparent;
        color: inherit;
        padding: 0.1rem;
        cursor: pointer;
        border-radius: var(--dlabsos-radius-full, 999px);
    }
    .dlabsos-pip-close:hover { background: rgb(255 255 255 / 0.12); }
    .dlabsos-pip-body { display: block; }
</style>
