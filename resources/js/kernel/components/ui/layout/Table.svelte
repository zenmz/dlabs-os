<!--
  Table — grid data sederhana. Membungkus atom .dlabsos-table* (app.css).
  `columns` = array { key, label, align? }. `rows` = array objek. Slot `cell`
  (let:row let:column) untuk render sel kustom; default = row[column.key].
  @dlabsos/ui.
-->
<script>
    export let columns = [];
    export let rows = [];
</script>

<table>
    <thead>
        <tr>
            {#each columns as col}
                <th style={col.align ? `text-align:${col.align}` : ''}>{col.label ?? col.key}</th>
            {/each}
        </tr>
    </thead>
    <tbody>
        {#each rows as row}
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
