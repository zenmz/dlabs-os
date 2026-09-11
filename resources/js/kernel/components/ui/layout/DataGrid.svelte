<!--
  DataGrid — Table tingkat lanjut: header sortable + sticky + kolom resizable.
  Membungkus atom .dlabsos-datagrid*. columns = { key, label, sortable?, align?,
  width? }. rows = objek. Slot `cell` (let:row let:column) untuk render kustom.
  Sort di-handle internal (klik header → asc/desc/none). Untuk data besar,
  virtualisasi masih di roadmap. @dlabsos/ui.
-->
<script>
    import ChevronUp from '@lucide/svelte/icons/chevron-up';
    import ChevronDown from '@lucide/svelte/icons/chevron-down';

    export let columns = [];
    export let rows = [];

    let sortKey = null;
    let sortDir = 1; // 1 asc, -1 desc
    let widths = {};

    function toggleSort(col) {
        if (!col.sortable) return;
        if (sortKey === col.key) {
            if (sortDir === 1) sortDir = -1;
            else { sortKey = null; } // siklus: asc → desc → none
        } else {
            sortKey = col.key;
            sortDir = 1;
        }
    }

    $: sorted = sortKey
        ? [...rows].sort((a, b) => {
              const av = a[sortKey], bv = b[sortKey];
              if (av === bv) return 0;
              return (av > bv ? 1 : -1) * sortDir;
          })
        : rows;

    function startResize(e, key) {
        e.stopPropagation();
        e.preventDefault();
        const startX = e.clientX;
        const th = e.currentTarget.closest('th');
        const startW = th.getBoundingClientRect().width;
        function move(ev) {
            widths = { ...widths, [key]: Math.max(48, startW + (ev.clientX - startX)) };
        }
        function up() {
            window.removeEventListener('pointermove', move);
            window.removeEventListener('pointerup', up);
        }
        window.addEventListener('pointermove', move);
        window.addEventListener('pointerup', up);
    }
</script>

<div class="dlabsos-datagrid-wrap">
    <table class="dlabsos-datagrid">
        <thead>
            <tr>
                {#each columns as col}
                    <th
                        class:is-sortable={col.sortable}
                        style={widths[col.key] ? `width:${widths[col.key]}px` : ''}
                        on:click={() => toggleSort(col)}
                    >
                        <span class="dlabsos-datagrid-th" style={col.align ? `text-align:${col.align}` : ''}>
                            {col.label ?? col.key}
                            {#if col.sortable && sortKey === col.key}
                                <span class="dlabsos-datagrid-sort">
                                    {#if sortDir === 1}<ChevronUp size={12} strokeWidth={2.2} />{:else}<ChevronDown size={12} strokeWidth={2.2} />{/if}
                                </span>
                            {/if}
                            <span class="dlabsos-datagrid-resizer" on:pointerdown={(e) => startResize(e, col.key)}></span>
                        </span>
                    </th>
                {/each}
            </tr>
        </thead>
        <tbody>
            {#each sorted as row}
                <tr>
                    {#each columns as col}
                        <td style={col.align ? `text-align:${col.align}` : ''}>
                            <slot name="cell" {row} column={col}>{row[col.key]}</slot>
                        </td>
                    {/each}
                </tr>
            {/each}
        </tbody>
    </table>
</div>

<style>
    @layer dlabsos.components {
        /* DataGrid — Table + header sortable/sticky + kolom resizable. */
        /* Bingkai luar: tabel jadi satu blok utuh, bukan garis-garis menggantung.
           Radius + overflow:auto sekaligus meng-clip sudut header/baris terakhir. */
        .dlabsos-datagrid-wrap {
            overflow: auto;
            max-height: 100%;
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md);
        }
        .dlabsos-datagrid {
            width: 100%;
            border-collapse: collapse;
            /* Netralkan bingkai baseline :where(table) — tanpa ini ada border
               kedua persis di dalam border wrapper. Layer dlabsos.components
               menang atas dlabsos-base, tapi HANYA untuk properti yang ditulis
               di sini. Pola sama dgn DataGridVirtual yg menetralkan anaknya. */
            border: none;
            border-radius: 0;
            font-size: var(--dlabsos-fs-sm);
        }
        .dlabsos-datagrid th {
            position: sticky;
            top: 0;
            z-index: 1;
            background: var(--dlabsos-panel-bg-muted);
            text-align: left;
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            border-bottom: 1px solid var(--dlabsos-panel-border);
            font-size: var(--dlabsos-fs-xs);
            text-transform: uppercase;
            letter-spacing: 0.03em;
            color: var(--dlabsos-text-muted);
            white-space: nowrap;
            user-select: none;
        }
        .dlabsos-datagrid th.is-sortable { cursor: pointer; }
        .dlabsos-datagrid th.is-sortable:hover { color: var(--dlabsos-text); }
        .dlabsos-datagrid-sort { display: inline-flex; vertical-align: middle; margin-left: 0.2rem; opacity: 0.7; }
        .dlabsos-datagrid td {
            padding: var(--dlabsos-space-2) var(--dlabsos-space-3);
            /* --dlabsos-divider-solid: DataGrid duduk di atas panel SOLID, bukan
               glass — --dlabsos-divider (putih-transparan) jadi tak kelihatan
               di light theme. Sama alasan dgn baseline <table> di app.css. */
            border-bottom: 1px solid var(--dlabsos-divider-solid);
        }
        .dlabsos-datagrid tbody tr:hover { background: var(--dlabsos-surface-hover); }
        /* Baris terakhir tanpa garis: kalau tidak, garis sel dempet 0px dgn
           border bawah wrapper → terlihat sebagai garis tebal/dobel. Baseline
           :where(tr:last-child td) tak menolong: kalah layer dari rule td
           di atas (dlabsos-base < dlabsos.components). */
        .dlabsos-datagrid tbody tr:last-child td { border-bottom: none; }
        .dlabsos-datagrid-resizer {
            position: absolute;
            top: 0;
            right: 0;
            width: 0.3rem;
            height: 100%;
            cursor: col-resize;
        }
        .dlabsos-datagrid th { position: sticky; }
        .dlabsos-datagrid th > .dlabsos-datagrid-th { position: relative; display: block; padding-right: 0.4rem; }
    }
</style>
