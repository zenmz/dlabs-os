<!--
  Avatar — gambar/inisial identitas dengan fallback. Membungkus atom .dlabsos-avatar.
  `src` gambar; kalau kosong/gagal, tampilkan inisial dari `name`. `size` px.
  @dlabsos/ui.
-->
<script>
    export let src = '';
    export let name = '';
    export let size = 32;

    let failed = false;
    $: initials = name
        .split(/\s+/)
        .filter(Boolean)
        .slice(0, 2)
        .map((w) => w[0]?.toUpperCase())
        .join('');
</script>

<span class="dlabsos-avatar" style="width:{size}px; height:{size}px; font-size:{size * 0.4}px">
    {#if src && !failed}
        <img {src} alt={name} on:error={() => (failed = true)} />
    {:else}
        {initials || '?'}
    {/if}
</span>

<style>
    @layer dlabsos.components {
    .dlabsos-avatar {
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 2rem;
        height: 2rem;
        border-radius: var(--dlabsos-radius-full);
        background: rgb(var(--dlabsos-blue-rgb) / 0.15);
        color: var(--dlabsos-blue);
        font-size: var(--dlabsos-fs-sm);
        font-weight: 600;
        overflow: hidden;
        flex-shrink: 0;
    }
    .dlabsos-avatar img { width: 100%; height: 100%; object-fit: cover; }
    }
</style>
