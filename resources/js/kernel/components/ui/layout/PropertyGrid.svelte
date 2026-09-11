<!--
  PropertyGrid — daftar key→value untuk properti objek (VS Properties / Xcode
  Inspector). Membungkus atom .dlabsos-propgrid + baris .dlabsos-row-kv. items =
  array { key, value }. Untuk editor inline, taruh kontrol lewat slot `value`
  (let:item). @dlabsos/ui.
-->
<script>
    export let items = [];
</script>

<div class="dlabsos-propgrid">
    {#each items as item}
        <div class="dlabsos-row-kv">
            <span>{item.key}</span>
            <span class="dlabsos-row-value">
                <slot name="value" {item}>{item.value}</slot>
            </span>
        </div>
    {/each}
</div>

<style>
    @layer dlabsos.components {
        /* PropertyGrid — reuse baris key↔value (VS Properties / Xcode Inspector).
           (.dlabsos-row-kv / .dlabsos-row-value = utility global) */
        .dlabsos-propgrid {
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
            overflow: hidden;
        }
    }
</style>
