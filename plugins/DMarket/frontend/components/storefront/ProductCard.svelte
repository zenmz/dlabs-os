<!-- Product card for Discover & Catalog, wrapped in a <button> (Card does not forward DOM click) for keyboard access; coming-soon cards are not clickable. -->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Card, Badge, Tag, Muted, Avatar, resolveIcon } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';

    export let product;

    const t = scopedT('dmarket');

    const dispatch = createEventDispatcher();

    $: IconCmp = resolveIcon(product.icon);

    function handleClick() {
        if (product.comingSoon) return;
        dispatch('select', product);
    }
</script>

<button
    type="button"
    class="dm-card"
    class:is-coming-soon={product.comingSoon}
    on:click={handleClick}
    disabled={product.comingSoon}
>
    <Card flush>
        <div class="dm-card-body">
            <div class="dm-card-icon">
                <svelte:component this={IconCmp} size={22} strokeWidth={1.6} />
            </div>
            <div class="dm-card-main">
                <div class="dm-card-title-row">
                    <span class="dm-card-name">{product.name}</span>
                    {#if product.badge}<Tag text={product.badge} />{/if}
                </div>
                <Muted as="p" text={product.tagline} />
                <div class="dm-card-footer">
                    <span class="dm-card-vendor">
                        <Avatar name={product.vendor} size={18} />
                        {product.vendor}
                        {#if product.vendorVerified}<Badge variant="accent" text="Verified" />{/if}
                    </span>
                    {#if product.comingSoon}
                        <Muted text={$t('card.comingSoon')} />
                    {:else}
                        <span class="dm-card-price">{product.price}</span>
                    {/if}
                </div>
            </div>
        </div>
    </Card>
</button>

<style>
    @layer dlabsos.components {
        .dm-card {
            display: block;
            width: 100%;
            text-align: left;
            padding: 0;
            border: none;
            background: none;
            cursor: pointer;
            border-radius: var(--dlabsos-radius-md);
            transition: transform 0.12s ease;
        }
        .dm-card:hover:not(:disabled) {
            transform: translateY(-1px);
        }
        .dm-card:disabled {
            cursor: default;
        }
        .dm-card.is-coming-soon :global(.dlabsos-card) {
            opacity: 0.6;
            border-style: dashed;
        }
        .dm-card-body {
            display: flex;
            gap: var(--dlabsos-space-3);
            padding: var(--dlabsos-space-3);
        }
        .dm-card-icon {
            flex: 0 0 auto;
            width: 2.5rem;
            height: 2.5rem;
            border-radius: var(--dlabsos-radius-md);
            background: rgb(var(--dlabsos-blue-rgb) / 0.12);
            color: var(--dlabsos-blue);
            display: flex;
            align-items: center;
            justify-content: center;
        }
        .dm-card-main {
            flex: 1;
            min-width: 0;
        }
        .dm-card-title-row {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
            margin-bottom: var(--dlabsos-space-1);
        }
        .dm-card-name {
            font-weight: 600;
            font-size: var(--dlabsos-fs-md);
        }
        .dm-card-footer {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: var(--dlabsos-space-2);
            margin-top: var(--dlabsos-space-2);
            font-size: var(--dlabsos-fs-sm);
        }
        .dm-card-vendor {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-1);
            color: var(--dlabsos-text-muted);
        }
        .dm-card-price {
            font-weight: 600;
        }
    }
</style>
