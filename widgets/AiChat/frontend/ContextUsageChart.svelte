<script>
    // Visualisasi kategori "Estimated usage by category" dari balasan /context
    // (lihat AiChat.svelte::extractContextChart) — satu bar tersegmentasi
    // proporsional + legenda, gaya sama dengan MemoryWidget/StorageWidget
    // (bar tersegmentasi), BUKAN niru tampilan kotak-kotak CLI interaktif.
    export let data = []; // [{ category, tokensStr, percent }]

    // 4 warna pertama pakai token tema (theme-aware); design system belum
    // punya token kategorikal lain jadi sisanya tetap hex tetap (bukan
    // token, tapi bukan pula "warna acak" - dipilih kontras & berbeda dari
    // 4 token di atas).
    const PALETTE = [
        'var(--dlabsos-blue)',
        'var(--dlabsos-green)',
        'var(--dlabsos-warn)',
        'var(--dlabsos-danger)',
        '#a855f7',
        '#ec4899',
        '#64748b',
        '#14b8a6',
    ];
</script>

{#if data.length > 0}
    <div class="ctx-chart">
        <div class="ctx-bar">
            {#each data as row, i}
                <span
                    class="ctx-bar-segment"
                    style:width="{Math.max(row.percent, 0)}%"
                    style:background={PALETTE[i % PALETTE.length]}
                    title="{row.category}: {row.percent}%"
                ></span>
            {/each}
        </div>
        <dl class="ctx-legend">
            {#each data as row, i}
                <div class="ctx-legend-row">
                    <span class="ctx-legend-dot" style:background={PALETTE[i % PALETTE.length]}></span>
                    <dt>{row.category}</dt>
                    <dd>{row.tokensStr} <span class="ctx-legend-pct">({row.percent}%)</span></dd>
                </div>
            {/each}
        </dl>
    </div>
{/if}

<style>
    .ctx-chart {
        margin: 0.3rem 0 0.6rem;
    }

    .ctx-bar {
        display: flex;
        width: 100%;
        height: 0.6rem;
        border-radius: 999px;
        overflow: hidden;
        background: var(--dlabsos-panel-border);
    }

    .ctx-bar-segment {
        height: 100%;
        transition: width 0.3s ease;
    }

    .ctx-legend {
        margin: 0.5rem 0 0;
        display: grid;
        grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));
        gap: 0.25rem 0.6rem;
    }

    .ctx-legend-row {
        display: flex;
        align-items: baseline;
        gap: 0.35rem;
        font-size: 0.7rem;
        min-width: 0;
    }

    .ctx-legend-dot {
        flex-shrink: 0;
        width: 0.5rem;
        height: 0.5rem;
        border-radius: 50%;
        align-self: center;
    }

    .ctx-legend-row dt {
        color: var(--dlabsos-text-muted);
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }

    .ctx-legend-row dd {
        margin: 0 0 0 auto;
        flex-shrink: 0;
        font-weight: 600;
        color: var(--dlabsos-text);
    }

    .ctx-legend-pct {
        font-weight: 400;
        color: var(--dlabsos-text-muted);
    }
</style>
