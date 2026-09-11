<!--
  CapabilityPicker — pemilih multi-select capability dari enum tertutup
  App\Licensing\Capability (dibocorkan lewat GET status, lihat ops.status.capabilities).
  Ganti input teks pisah-koma lama: cegah salah ketik yang baru ketahuan jauh
  di belakang saat verifier cert menolak string tak dikenal. Chip terpilih +
  Popover berisi checklist bisa dicari. bind:value = array string.
-->
<script>
    import { Popover, Chip, Checkbox, Input } from '@dlabsos/ui';
    import Plus from '@lucide/svelte/icons/plus';

    export let value = [];
    export let options = [];

    let open = false;
    let search = '';

    $: filtered = search
        ? options.filter((o) => o.toLowerCase().includes(search.toLowerCase()))
        : options;

    function toggle(cap) {
        value = value.includes(cap) ? value.filter((c) => c !== cap) : [...value, cap];
    }

    function remove(cap) {
        value = value.filter((c) => c !== cap);
    }
</script>

<div class="dmo-cap-picker">
    {#each value as cap (cap)}
        <Chip label={cap} removable on:remove={() => remove(cap)} />
    {/each}

    <Popover bind:open side="bottom" align="start">
        <button type="button" class="dmo-cap-add" slot="trigger">
            <Plus size={13} strokeWidth={2} /> pilih
        </button>

        <div class="dmo-cap-menu">
            <Input size="sm" bind:value={search} placeholder="Cari…" />
            <div class="dmo-cap-list">
                {#each filtered as cap (cap)}
                    <Checkbox checked={value.includes(cap)} label={cap} on:change={() => toggle(cap)} />
                {:else}
                    <p class="dmo-hint">Tak ada hasil.</p>
                {/each}
            </div>
        </div>
    </Popover>
</div>

<style>
    @layer dlabsos.components {
        .dmo-cap-picker { display: flex; align-items: center; gap: var(--dlabsos-space-1); flex-wrap: wrap; }
        .dmo-cap-add {
            display: inline-flex; align-items: center; gap: 0.25rem;
            border: 1px dashed var(--dlabsos-panel-border); background: transparent;
            color: var(--dlabsos-text-muted); border-radius: var(--dlabsos-radius-full);
            padding: 0.1rem 0.55rem 0.1rem 0.4rem; font-size: var(--dlabsos-fs-xs); cursor: pointer;
        }
        .dmo-cap-add:hover { color: var(--dlabsos-text); border-color: var(--dlabsos-text-muted); }
        .dmo-cap-menu { display: flex; flex-direction: column; gap: var(--dlabsos-space-2); min-width: 14rem; padding: var(--dlabsos-space-1); }
        .dmo-cap-list { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); max-height: 12rem; overflow: auto; }
        .dmo-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); }
    }
</style>
