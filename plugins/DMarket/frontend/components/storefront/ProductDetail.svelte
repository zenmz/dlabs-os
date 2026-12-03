<!-- App Store ProductDetail: PageHeader nav canBack + Stack + Thumbnail 72x72 + Rating + StatTile info strip + Bundle Upsell + Carousel + SettingsList offers. -->
<script>
    import { createEventDispatcher } from 'svelte';
    import {
        PageHeader, Stack, Grid, StatTile, Thumbnail, Rating, Badge, Tag, Chip,
        Muted, Avatar, Button, Card, Carousel, EmptyState, Alert, SectionTitle, SettingsList, Row,
    } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';
    import { formatOfferPrice, formatOriginalPrice, offerPriceType, resolveAssetUrl, toStorefrontCard } from '../../lib/format.js';
    import PaymentChannelList from './PaymentChannelList.svelte';

    let { product, backLabel = 'Katalog' } = $props();

    const { store } = useDmarket();
    const t = scopedT('dmarket');
    const dispatch = createEventDispatcher();

    const BUNDLE_MEMBER_IDS = ['dlabsos-core', 'plugin:dspec', 'plugin:dproject', 'plugin:dcode'];

    const showUpsell = $derived(BUNDLE_MEMBER_IDS.includes(product.id));
    const bundleEntry = $derived(store.products.find((e) => e.product?.product_id === 'bundle:dlabs-pro-suite') ?? null);
    const sellerPeer = $derived(product.assetPeer ?? store.offersFor(product.id)[0]?.seller_endpoint_id ?? null);
    const screenshots = $derived(
        (product.screenshots ?? []).map((file) => ({
            file,
            src: resolveAssetUrl(store.apiBase, product.id, file, sellerPeer),
        })),
    );

    function goBack() {
        dispatch('back');
    }

    function order(offer) {
        dispatch('order', offer);
    }

    function openBundle() {
        if (!bundleEntry) return;
        const card = toStorefrontCard(bundleEntry.product, bundleEntry.offers, store.apiBase);
        if (card) dispatch('select', card);
    }
</script>

<PageHeader title={product.name} nav canBack on:back={goBack} level={1}>
    <span slot="actions">
        <Muted text={backLabel} />
    </span>
</PageHeader>

<Stack gap={4}>
    <Card>
        <Stack direction="row" align="start" gap={4}>
            <div class="dm-detail-icon">
                <Thumbnail src={product.iconUrl ?? ''} alt={product.name} icon={product.icon} ratio="1 / 1" />
            </div>
            <div class="dm-detail-main">
                <div class="dm-detail-title-row">
                    <h2>{product.name}</h2>
                    {#if product.isBundle}<Badge variant="accent" text={$t('detail.bundleBadge')} />{/if}
                    {#if product.badge}<Tag text={product.badge} />{/if}
                </div>
                <Muted as="p" text={product.tagline} />
                <div class="dm-detail-vendor">
                    <button type="button" class="dm-vendor-link" on:click={() => dispatch('openStore', product)}>
                        <Avatar name={product.vendor} size={18} />
                        <span>{product.vendor}</span>
                    </button>
                    {#if product.vendorVerified}<Badge variant="accent" text={$t('detail.verified')} />{/if}
                    <Rating readonly value={Math.round(product.rating ?? 5)} size={13} />
                </div>
            </div>
        </Stack>
    </Card>

    <Grid min="11rem" gap={3}>
        <StatTile label={$t('detail.category')} value={product.category} />
        <StatTile label={$t('detail.compat')} value={`v${product.minKernel}+`} />
        <StatTile label={$t('detail.productId')} value={product.id} />
    </Grid>

    {#if showUpsell && bundleEntry}
        <Alert variant="info" title={$t('detail.bundleUpsellTitle')}>
            <div class="dm-alert-content">
                <span>{$t('detail.bundleUpsellDesc')}</span>
                <Button variant="primary" on:click={openBundle}>{$t('detail.viewBundle')}</Button>
            </div>
        </Alert>
    {/if}

    {#if product.isBundle && product.bundleItems?.length}
        <Card title={$t('detail.bundleIncludes')}>
            <Stack direction="row" wrap gap={2}>
                {#each product.bundleItems as itemId (itemId)}
                    <Chip label={itemId} />
                {/each}
            </Stack>
        </Card>
    {/if}

    {#if screenshots.length > 0}
        <Stack gap={2}>
            <SectionTitle text={$t('detail.preview')} />
            <Carousel slides={screenshots}>
                <div slot="slide" let:slide class="dm-preview-slide">
                    <img src={slide.src} alt={product.name} class="dm-preview-img" />
                </div>
            </Carousel>
        </Stack>
    {/if}

    <Card title={$t('detail.description')}>
        <p class="dm-detail-desc">{product.description}</p>
    </Card>

    <Stack gap={2}>
        <SectionTitle text={$t('detail.buyOptions')} />
        {#if store.offersFor(product.id).length === 0}
            <EmptyState icon="tag" title={$t('detail.noOffersTitle')} description={$t('detail.noOffersDesc')} />
        {:else}
            <SettingsList>
                {#each store.offersFor(product.id) as offer (offer.offer_id)}
                    <Row
                        icon="tag"
                        title={formatOfferPrice(offer)}
                        description={offerPriceType(offer) === 'subscription' ? $t('detail.subscription', { days: offer.term_days ?? '?' }) : 'Lifetime'}
                        value={formatOriginalPrice(offer) ?? ''}
                    >
                        <Button slot="trailing" variant="primary" on:click={() => order(offer)}>
                            {(offer.amount_minor ?? 0) === 0 ? $t('detail.getFree') : $t('detail.submitOrder')}
                        </Button>
                    </Row>
                {/each}
            </SettingsList>
            {#each store.offersFor(product.id).filter((o) => o.payment_channels?.length) as offer (offer.offer_id)}
                <Card title={`${$t('channels.title')} · ${formatOfferPrice(offer)}`}>
                    <p class="dm-channels-hint">{$t('channels.hint')}</p>
                    <PaymentChannelList channels={offer.payment_channels} apiBase={store.apiBase} peer={offer.seller_endpoint_id} />
                </Card>
            {/each}
        {/if}
    </Stack>
</Stack>

<style>
    @layer dlabsos.components {
        .dm-alert-content { display: flex; align-items: center; justify-content: space-between; gap: var(--dlabsos-space-3); flex-wrap: wrap; }
        .dm-channels-hint { margin: 0 0 var(--dlabsos-space-2); font-size: var(--dlabsos-fs-sm); color: var(--dlabsos-text-muted); }
        .dm-detail-icon {
            flex: 0 0 auto;
            width: 4.5rem;
            height: 4.5rem;
            border-radius: var(--dlabsos-radius-lg);
            overflow: hidden;
        }
        .dm-detail-main {
            flex: 1;
            min-width: 0;
        }
        .dm-detail-title-row {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
            flex-wrap: wrap;
        }
        .dm-detail-title-row h2 {
            margin: 0;
            font-size: var(--dlabsos-fs-xl);
        }
        .dm-detail-vendor {
            display: flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
            margin-top: var(--dlabsos-space-2);
            font-size: var(--dlabsos-fs-sm);
            color: var(--dlabsos-text-muted);
        }
        .dm-vendor-link {
            display: inline-flex;
            align-items: center;
            gap: var(--dlabsos-space-2);
            border: none;
            background: transparent;
            padding: 0;
            color: var(--dlabsos-blue);
            font: inherit;
            cursor: pointer;
        }
        .dm-vendor-link:hover {
            text-decoration: underline;
        }
        .dm-preview-slide {
            border-radius: var(--dlabsos-radius-md);
            overflow: hidden;
            height: 16rem;
        }
        .dm-preview-img {
            width: 100%;
            height: 100%;
            object-fit: cover;
            display: block;
        }
        .dm-detail-desc {
            line-height: 1.65;
            margin: 0;
        }
    }
</style>
