<!-- DialogFooter: pinned dialog action bar (`flex-shrink: 0`) with optional leading slot for status/secondary actions. Part of @dlabsos/ui. -->
<script>
    export let align = 'end'; // 'end' | 'between'

    let klass = '';
    export { klass as class };
</script>

<footer
    class="dlabsos-modal-actions dlabsos-dialog-footer {klass}"
    class:is-between={align === 'between' || $$slots.leading}
    {...$$restProps}
>
    {#if $$slots.leading}
        <div class="dlabsos-dialog-footer-leading">
            <slot name="leading" />
        </div>
    {/if}
    <div class="dlabsos-dialog-footer-buttons">
        <slot />
    </div>
</footer>

<style>
    @layer dlabsos.components {
        .dlabsos-dialog-footer {
            width: 100%;
        }

        .dlabsos-dialog-footer.is-between {
            justify-content: space-between;
        }

        .dlabsos-dialog-footer-leading {
            min-width: 0;
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
        }

        .dlabsos-dialog-footer-buttons {
            display: flex;
            align-items: center;
            justify-content: flex-end;
            flex-wrap: wrap;
            gap: var(--dlabsos-space-2);
        }
    }
</style>
