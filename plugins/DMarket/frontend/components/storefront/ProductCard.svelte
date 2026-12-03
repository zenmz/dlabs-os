<!-- App Store / Play Store ProductCard: supports `showcase` (16:9 banner + app icon + rating + price) and `compact` (app icon + rating + tag + price) modes using @dlabsos/ui Thumbnail, Rating, Card, Badge, Tag, Button. -->
<script>
    import { createEventDispatcher } from 'svelte';
    import { Card, Badge, Tag, Muted, Button, Thumbnail, Rating } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';

    let { product, compact = false, showcase = false } = $props();

    const t = scopedT('dmarket');
    const dispatch = createEventDispatcher();

    function handleSelect() {
        if (product.comingSoon) return;
        dispatch('select', product);
    }
</script>

{#if showcase}
    <Card clickable={!product.comingSoon} flush on:click={handleSelect}>
        <div class="dm-showcase-banner">
            <Thumbnail
                src={product.bannerUrl ?? ''}
                alt={product.name}
                icon={product.icon}
                ratio="16 / 9"
            />
        </div>
        <div class="dm-showcase-body">
            <div class="dm-icon-box">
                <Thumbnail
                    src={product.iconUrl ?? ''}
                    alt={product.name}
                    icon={product.icon}
                    ratio="1 / 1"
                />
            </div>
            <div class="dm-row-main">
                <div class="dm-row-title">
                    <span class="dm-app-name">{product.name}</span>
                    {#if product.discountPct}
                        <Badge variant="accent" text={`-${product.discountPct}%`} />
                    {/if}
                </div>
                <div class="dm-rating-row">
                    <Rating readonly value={Math.round(product.rating ?? 5)} size={13} />
                    <Tag text={product.category} />
                </div>
            </div>
            <div class="dm-row-cta">
                {#if product.comingSoon}
                    <Muted text={$t('card.comingSoon')} />
                {:else}
                    <Button variant={product.isBundle ? 'primary' : 'secondary'} on:click={handleSelect}>
                        {product.isFree ? $t('card.free') : product.price}
                    </Button>
                {/if}
            </div>
        </div>
    </Card>
{:else if compact}
    <Card clickable={!product.comingSoon} on:click={handleSelect}>
        <div class="dm-row" class:is-coming-soon={product.comingSoon}>
            <div class="dm-icon-box">
                <Thumbnail
                    src={product.iconUrl ?? ''}
                    alt={product.name}
                    icon={product.icon}
                    ratio="1 / 1"
                />
            </div>
            <div class="dm-row-main">
                <div class="dm-row-title">
                    <span class="dm-app-name">{product.name}</span>
                    {#if product.discountPct}
                        <Badge variant="accent" text={`-${product.discountPct}%`} />
                    {:else if product.isBundle}
                        <Tag text={$t('card.bundle')} />
                    {/if}
                </div>
                <Muted as="p" text={product.tagline} />
                <div class="dm-rating-row">
                    <Rating readonly value={Math.round(product.rating ?? 5)} size={12} />
                    <Muted text={product.category} />
                </div>
            </div>
            <div class="dm-row-cta">
                {#if product.comingSoon}
                    <Muted text={$t('card.comingSoon')} />
                {:else}
                    {#if product.originalPrice}
                        <span class="dm-price-old">{product.originalPrice}</span>
                    {/if}
                    <Button variant={product.isBundle ? 'primary' : 'secondary'} on:click={handleSelect}>
                        {product.isFree ? $t('card.free') : product.price}
                    </Button>
                {/if}
            </div>
        </div>
    </Card>
{:else}
    <Card clickable={!product.comingSoon} on:click={handleSelect}>
        <div class="dm-row" class:is-coming-soon={product.comingSoon}>
            <div class="dm-icon-box">
                <Thumbnail
                    src={product.iconUrl ?? ''}
                    alt={product.name}
                    icon={product.icon}
                    ratio="1 / 1"
                />
            </div>
            <div class="dm-row-main">
                <div class="dm-row-title">
                    <span class="dm-app-name">{product.name}</span>
                    {#if product.discountPct}
                        <Badge variant="accent" text={`-${product.discountPct}%`} />
                    {/if}
                </div>
                <Muted as="p" text={product.tagline} />
            </div>
            <div class="dm-row-cta">
                <Button variant="secondary" on:click={handleSelect}>
                    {product.isFree ? $t('card.free') : (product.price ?? $t('card.comingSoon'))}
                </Button>
            </div>
        </div>
    </Card>
{/if}

<style>
    @layer dlabsos.components {
        .dm-showcase-banner {
            width: 100%;
            overflow: hidden;
        }
        .dm-showcase-body {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-3);
            padding: var(--dlabsos-space-3);
        }
        .dm-row {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-3);
        }
        .dm-row.is-coming-soon {
            opacity: 0.6;
        }
        .dm-icon-box {
            flex: 0 0 auto;
            width: 3.25rem;
            height: 3.25rem;
            border-radius: var(--dlabsos-radius-lg);
            overflow: hidden;
        }
        .dm-row-main {
            flex: 1;
            min-width: 0;
            display: flex;
            flex-direction: column;
            gap: 0.15rem;
        }
        .dm-row-main :global(p) {
            margin: 0;
            white-space: nowrap;
            overflow: hidden;
            text-overflow: ellipsis;
        }
        .dm-row-title {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
        }
        .dm-app-name {
            font-weight: 600;
            font-size: var(--dlabsos-fs-md);
            white-space: nowrap;
            overflow: hidden;
            text-overflow: ellipsis;
        }
        .dm-rating-row {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
        }
        .dm-row-cta {
            flex: 0 0 auto;
            display: flex;
            flex-direction: column;
            align-items: flex-end;
            gap: 0.15rem;
        }
        .dm-price-old {
            font-size: var(--dlabsos-fs-xs);
            color: var(--dlabsos-text-muted);
            text-decoration: line-through;
        }
    }
</style>
