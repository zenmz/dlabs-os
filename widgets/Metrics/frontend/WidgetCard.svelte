<script>
    // Card glass dasar dipakai bareng oleh semua widget di rail kanan-atas
    // (CPUWidget/StorageWidget/MemoryWidget). Efek hover (tilt + kilauan +
    // cursor pointer) sama di semua card. onClick opsional — kalau diberikan,
    // seluruh card jadi tombol beneran (role="button", buka window dsb, ala
    // CPUWidget). Tanpa onClick, card tetap terasa interaktif secara visual
    // tapi aksinya cuma di tombol kecil di dalam (mis. "Release"/"Free Up").
    export let onClick = null;
    // Dipakai sebagai fallback target genie effect (lihat Window.svelte) untuk
    // window yang dibuka dari widget ini tapi tidak punya ikon dock sendiri
    // (mis. System Monitor dibuka dari CPUWidget, bukan dari dock).
    export let sourceId = null;

    function onKeydown(e) {
        if (onClick && (e.key === 'Enter' || e.key === ' ')) onClick();
    }
</script>

<div
    class="widget-card"
    class:is-clickable={!!onClick}
    role={onClick ? 'button' : null}
    tabindex={onClick ? 0 : null}
    data-window-source={sourceId}
    on:click={onClick}
    on:keydown={onKeydown}
>
    <slot />
</div>

<style>
    .widget-card {
        position: relative;
        /* Fluid width+height (bukan lagi width:19rem fixed / tinggi auto) —
           mengisi PERSIS colSpan×rowSpan yang direservasi grid (`.grid-slot`
           stretch, WidgetHost.svelte), sama seperti AiChat/Greeting. Flex
           column supaya konten anak (dirender via <slot/>) bisa mendorong
           elemen paling bawahnya sendiri ke tepi kartu lewat `margin-top:auto`
           (lihat CPUWidget/StorageWidget/MemoryWidget) — kartu jadi valid di
           rowSpan berapa pun tanpa dead-space atau overflow. */
        width: 100%;
        height: 100%;
        box-sizing: border-box;
        display: flex;
        flex-direction: column;
        padding: 1.1rem 1.15rem 1rem;
        border-radius: 1.1rem;
        border: 1px solid var(--dlabsos-surface-border);
        /* Opacity kecil — biar blur-nya yang dominan kelihatan,
           bukan warna solid putih di atasnya. */
        background: var(--dlabsos-surface-soft);
        overflow: hidden;
        transform: perspective(700px) rotateX(0deg) rotateY(0deg) translateY(0) scale(1);
        transform-origin: center bottom;
        transition: transform 320ms cubic-bezier(0.16, 1, 0.3, 1);
        backdrop-filter: blur(4px) saturate(180%);
        box-shadow: 0 8px 20px -8px rgb(30 41 59 / 0.35);
        /* Layer GPU sendiri buat transform — kalau tidak, browser bisa
           promote/demote layer tiap frame pas hover mulai/berhenti, dan itu
           yang bikin animasinya kerasa patah-patah, bukan mulus. */
        will-change: transform;
        /* Cursor pointer di semua card, klik-able atau tidak — biar konsisten
           dengan efek tilt+kilauan yang sekarang juga berlaku di semua card. */
        cursor: pointer;
    }

    /* Shadow yang membesar saat hover dipisah dari box-shadow dasar (elemen
       sendiri, transisi opacity) — interpolasi box-shadow langsung itu berat
       (repaint tiap frame, tidak di-composite GPU), kalau jalan bareng
       transform 3D + backdrop-filter hasilnya patah-patah. Opacity murah dan
       jalan di GPU, jadi tetap mulus meski bareng animasi lain. */
    .widget-card::after {
        content: '';
        position: absolute;
        inset: 0;
        border-radius: inherit;
        box-shadow: 0 20px 36px -12px rgb(30 41 59 / 0.5);
        opacity: 0;
        transition: opacity 320ms cubic-bezier(0.16, 1, 0.3, 1);
        pointer-events: none;
    }

    /* Kilauan glass yang menyapu dari kiri ke kanan saat hover — semua card, klik-able atau tidak. */
    .widget-card::before {
        content: '';
        position: absolute;
        inset: 0;
        background: linear-gradient(
            115deg,
            transparent 0%,
            transparent 38%,
            rgb(255 255 255 / 0.65) 50%,
            transparent 62%,
            transparent 100%
        );
        transform: translateX(-130%);
        transition: transform 650ms ease;
        will-change: transform;
        pointer-events: none;
    }

    .widget-card:hover {
        transform: perspective(700px) rotateX(4deg) rotateY(-3deg) translateY(-5px) scale(1.015);
    }

    .widget-card:hover::after {
        opacity: 1;
    }

    .widget-card:hover::before {
        transform: translateX(130%);
    }
</style>
