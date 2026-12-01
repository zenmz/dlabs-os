<!--
  ContextMenu (primitive) — klik-kanan pada area slot memunculkan menu di posisi
  kursor. Dibangun di atas bits-ui ContextMenu (portal ke document.body + floating-ui)
  supaya posisinya BENAR meski berada di dalam ancestor ber-transform (window desktop)
  — `position:fixed` manual akan salah offset di sana. Styling pakai atom .dlabsos-menu*.
  Beda dari kernel/desktop/ContextMenu.svelte (khusus chrome desktop). @dlabsos/ui.

  items = { label, icon?, danger?, separator?, onSelect?, header?, checked?, selected?, submenu? }.
    header   → judul non-interaktif (tebal, tak bisa dipilih).
    checked  → tampilkan ✓ di depan (menggeser icon; ala menu "toggle" macOS).
    selected → item ter-highlight solid biru (pilihan aktif), beda dari hover tint.
    submenu  → array item bersarang (chevron ▸, buka submenu; rekursif).
  Rendering item didelegasikan ke ContextMenuNodes.svelte (rekursif utk submenu).
  Emit 'select' saat item non-submenu dipilih.

  `triggerClass` diteruskan ke elemen pembungkus slot. Perlu saat pemicunya harus
  menghilang dari layout induknya — mis. ubin di dalam <Grid>, yang akan berhenti
  jadi sel grid begitu ada div pembungkus di antaranya: isi `display: contents`
  di sana. Kosong = pembungkus div biasa seperti sebelumnya.
-->
<script>
    import { ContextMenu } from 'bits-ui';
    import { createEventDispatcher } from 'svelte';
    import ContextMenuNodes from './ContextMenuNodes.svelte';

    export let items = [];
    export let triggerClass = '';
    const dispatch = createEventDispatcher();

    function choose(item) {
        item.onSelect?.(item);
        dispatch('select', item);
    }
</script>

<ContextMenu.Root>
    <ContextMenu.Trigger class={triggerClass}>
        <slot />
    </ContextMenu.Trigger>
    <ContextMenu.Portal>
        <ContextMenu.Content class="dlabsos-menu" sideOffset={0} alignOffset={0} onOpenAutoFocus={(e) => e.preventDefault()}>
            <ContextMenuNodes {items} {choose} />
        </ContextMenu.Content>
    </ContextMenu.Portal>
</ContextMenu.Root>
