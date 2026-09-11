<!--
  Timeline — daftar kejadian berurut waktu dengan konektor (activity log). Membungkus
  atom .dlabsos-timeline*. items = { title, time?, variant?('default'|'success'|
  'danger'|'muted'), description? }. Slot `item` (let:item) untuk konten kustom.
  @dlabsos/ui.
-->
<script>
    export let items = [];
</script>

<div class="dlabsos-timeline">
    {#each items as item, i}
        <div class="dlabsos-timeline-item">
            <div class="dlabsos-timeline-rail">
                <span
                    class="dlabsos-timeline-dot"
                    class:is-success={item.variant === 'success'}
                    class:is-danger={item.variant === 'danger'}
                    class:is-muted={item.variant === 'muted'}
                ></span>
                {#if i < items.length - 1}<span class="dlabsos-timeline-line"></span>{/if}
            </div>
            <div class="dlabsos-timeline-content">
                <slot name="item" {item}>
                    {#if item.time}<div class="dlabsos-timeline-time">{item.time}</div>{/if}
                    <div class="dlabsos-timeline-title">{item.title}</div>
                    {#if item.description}<div class="dlabsos-muted">{item.description}</div>{/if}
                </slot>
            </div>
        </div>
    {/each}
</div>

<style>
    @layer dlabsos.components {
    /* Timeline — daftar kejadian dengan konektor. (.dlabsos-muted = utility global) */
    .dlabsos-timeline { display: flex; flex-direction: column; }
    .dlabsos-timeline-item { display: flex; gap: var(--dlabsos-space-3); }
    .dlabsos-timeline-rail { display: flex; flex-direction: column; align-items: center; }
    .dlabsos-timeline-dot {
        width: 0.7rem; height: 0.7rem; border-radius: var(--dlabsos-radius-full);
        background: var(--dlabsos-blue); flex-shrink: 0; margin-top: 0.2rem;
    }
    .dlabsos-timeline-dot.is-success { background: var(--dlabsos-green); }
    .dlabsos-timeline-dot.is-danger { background: var(--dlabsos-danger); }
    .dlabsos-timeline-dot.is-muted { background: var(--dlabsos-status-muted); }
    .dlabsos-timeline-line { flex: 1; width: 2px; background: var(--dlabsos-divider); margin: 0.2rem 0; min-height: 0.8rem; }
    .dlabsos-timeline-content { padding-bottom: var(--dlabsos-space-4); }
    .dlabsos-timeline-time { font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); }
    .dlabsos-timeline-title { font-size: var(--dlabsos-fs-sm); font-weight: 600; color: var(--dlabsos-text); }
    }
</style>
