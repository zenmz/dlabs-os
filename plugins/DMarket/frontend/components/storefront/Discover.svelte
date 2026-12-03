<!-- App Store / Play Store Discover: PageHeader + Stack + Hero Carousel + 2-Col Story Cards + Play Store Featured Showcase + App List + P2P SettingsList/Row. -->
<script>
    import { createEventDispatcher } from 'svelte';
    import {
        PageHeader, Stack, Grid, Card, Carousel, Thumbnail,
        SettingsList, Row, Badge, Tag, Button, Muted, EmptyState, Alert, SectionTitle,
    } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';
    import { toStorefrontCard } from '../../lib/format.js';
    import ProductCard from './ProductCard.svelte';

    const { store } = useDmarket();
    const t = scopedT('dmarket');
    const dispatch = createEventDispatcher();

    const cards = $derived(
        store.products
            .map((entry) => toStorefrontCard(entry.product, entry.offers, store.apiBase))
            .filter(Boolean),
    );

    const bundleCard = $derived(cards.find((c) => c.id === 'bundle:dlabs-pro-suite') ?? null);
    const coreCard = $derived(cards.find((c) => c.id === 'dlabsos-core') ?? null);
    const dspecCard = $derived(cards.find((c) => c.id === 'plugin:dspec') ?? null);
    const dcodeCard = $derived(cards.find((c) => c.id === 'plugin:dcode') ?? null);
    const showcaseCards = $derived(
        cards.filter((c) => c.bannerUrl && c.id !== 'bundle:dlabs-pro-suite' && c.id !== 'dlabsos-core').slice(0, 2),
    );
    const essentialCards = $derived(
        cards.filter((c) => c.id !== 'bundle:dlabs-pro-suite').slice(0, 6),
    );

    const heroSlides = $derived([
        ...(bundleCard ? [{
            id: bundleCard.id,
            eyebrow: $t('discover.heroBundleEyebrow'),
            title: 'DLabs Pro Suite',
            subtitle: 'DLabsOS + DSpec + DProject + DCode — Rp 1.000.000/thn',
            image: `${store.apiBase}/assets/store-hero-bundle.jpg`,
            card: bundleCard,
        }] : []),
        ...(coreCard ? [{
            id: coreCard.id,
            eyebrow: $t('discover.heroCoreEyebrow'),
            title: coreCard.name,
            subtitle: coreCard.tagline,
            image: `${store.apiBase}/assets/store-hero-core.jpg`,
            card: coreCard,
        }] : []),
    ]);

    const storyCards = $derived([
        ...(dspecCard ? [{
            id: 'story-dspec',
            eyebrow: $t('discover.storyDspecEyebrow'),
            title: $t('discover.storyDspecTitle'),
            desc: $t('discover.storyDspecDesc'),
            image: dspecCard.bannerUrl ?? `${store.apiBase}/plugins/dspec/assets/banner.jpg`,
            card: dspecCard,
        }] : []),
        ...(dcodeCard ? [{
            id: 'story-dev',
            eyebrow: $t('discover.storyDcodeEyebrow'),
            title: $t('discover.storyDcodeTitle'),
            desc: $t('discover.storyDcodeDesc'),
            image: dcodeCard.bannerUrl ?? `${store.apiBase}/plugins/dcode/assets/banner.jpg`,
            card: dcodeCard,
        }] : []),
    ]);

    function select(card) {
        if (card) dispatch('select', card);
    }

    function seeAll() {
        dispatch('seeAll');
    }
</script>

<PageHeader title={$t('nav.discover')} nav={false} level={1} />

<Stack gap={5}>
    {#if store.loadingCatalog}
        <EmptyState icon="loader" title={$t('discover.loadingTitle')} description={$t('discover.loadingDesc')} />
    {:else if cards.length === 0}
        <EmptyState
            icon="package-search"
            title={$t('discover.emptyTitle')}
            description={store.catalogSettling ? $t('discover.settling') : $t('discover.noCore')}
        />
    {:else}
        {#if heroSlides.length > 0}
            <Carousel slides={heroSlides} options={{ loop: false, align: 'start' }}>
                <div slot="slide" let:slide>
                    <Card clickable on:click={() => select(slide.card)} flush>
                        <div class="dm-hero-frame">
                            <img src={slide.image} alt={slide.title} class="dm-hero-img" />
                            <div class="dm-hero-overlay">
                                <span class="dm-hero-eyebrow">{slide.eyebrow}</span>
                                <h2>{slide.title}</h2>
                                <p>{slide.subtitle}</p>
                            </div>
                        </div>
                    </Card>
                </div>
            </Carousel>
        {/if}

        {#if storyCards.length > 0}
            <Grid min="22rem" gap={4}>
                {#each storyCards as story (story.id)}
                    <Card clickable on:click={() => select(story.card)}>
                        <Stack direction="row" align="center" justify="between" gap={4}>
                            <div class="dm-story-text">
                                <span class="dm-story-eyebrow">{story.eyebrow}</span>
                                <h3>{story.title}</h3>
                                <Muted as="p" text={story.desc} />
                            </div>
                            <div class="dm-story-circle">
                                <Thumbnail src={story.image} alt={story.title} ratio="1 / 1" />
                            </div>
                        </Stack>
                    </Card>
                {/each}
            </Grid>
        {/if}

        {#if showcaseCards.length > 0}
            <Stack gap={3}>
                <div class="dm-section-bar">
                    <SectionTitle text={$t('discover.featuredTitle')} />
                    <Button variant="ghost" on:click={seeAll}>{$t('discover.seeAll')}</Button>
                </div>
                <Grid min="22rem" gap={4}>
                    {#each showcaseCards as card (card.id)}
                        <ProductCard product={card} showcase on:select={() => select(card)} />
                    {/each}
                </Grid>
            </Stack>
        {/if}

        <Stack gap={3}>
            <div class="dm-section-bar">
                <SectionTitle text={$t('discover.essentials')} />
                <Button variant="ghost" on:click={seeAll}>{$t('discover.seeAll')}</Button>
            </div>
            <Grid min="21rem" gap={3}>
                {#each essentialCards as card (card.id)}
                    <ProductCard product={card} compact on:select={() => select(card)} />
                {/each}
            </Grid>
        </Stack>

        <Stack gap={3}>
            <SectionTitle text={$t('discover.contactsTitle')} />
            {#if store.reachableContacts.length === 0}
                <Muted text={$t('discover.contactsEmpty')} />
            {:else}
                <SettingsList>
                    {#each store.reachableContacts as contact (contact.endpoint_id)}
                        <Row
                            interactive
                            icon="user-check"
                            title={contact.display_name}
                            description={$t('discover.contactApps', { n: contact.apps.length })}
                            value={$t(contact.trusted ? 'discover.trusted' : 'discover.contact')}
                            chevron
                            on:click={() => dispatch('openStore', contact.endpoint_id)}
                        >
                            <Badge slot="badges" variant="accent" text={$t('discover.online')} />
                        </Row>
                    {/each}
                </SettingsList>
            {/if}
        </Stack>

        <Stack gap={3}>
            <SectionTitle text={$t('discover.nearbyTitle')} />
            <Alert variant="info">{$t('discover.nearbyDesc')}</Alert>
            {#if store.nearbyPeers.length === 0}
                <Muted text={$t('discover.nearbyEmpty')} />
            {:else}
                <SettingsList>
                    {#each store.nearbyPeers as peer (peer.endpoint_id)}
                        <Row
                            icon="radio"
                            title={peer.display_name}
                            description={peer.transport === 'lan_mdns' ? 'LAN mDNS Discovery' : 'P2P Presence'}
                        >
                            <Badge
                                slot="badges"
                                variant={peer.trust_status === 'verified_mirror' ? 'accent' : peer.trust_status === 'trusted_contact' ? 'neutral' : 'warning'}
                                text={$t(peer.trust_status === 'verified_mirror' ? 'discover.verifiedMirror' : peer.trust_status === 'trusted_contact' ? 'discover.trustedContact' : 'discover.unknownPeer')}
                            />
                            <Button slot="trailing" variant="secondary" on:click={() => store.connectPeer(peer.endpoint_id)}>
                                {$t('discover.connect')}
                            </Button>
                        </Row>
                    {/each}
                </SettingsList>
            {/if}
        </Stack>
    {/if}
</Stack>

<style>
    @layer dlabsos.components {
        .dm-hero-frame {
            position: relative;
            height: 17rem;
            overflow: hidden;
        }
        .dm-hero-img {
            width: 100%;
            height: 100%;
            object-fit: cover;
            display: block;
        }
        .dm-hero-overlay {
            position: absolute;
            inset: 0;
            padding: var(--dlabsos-space-6);
            display: flex;
            flex-direction: column;
            justify-content: flex-start;
            gap: var(--dlabsos-space-2);
            background: linear-gradient(90deg, rgb(0 0 0 / 0.45) 0%, rgb(0 0 0 / 0.1) 55%, transparent 100%);
            color: var(--dlabsos-text-on-accent);
        }
        .dm-hero-eyebrow {
            font-size: var(--dlabsos-fs-xs);
            font-weight: 700;
            letter-spacing: 0.06em;
            opacity: 0.9;
        }
        .dm-hero-overlay h2 {
            margin: 0;
            font-size: 1.75rem;
            font-weight: 700;
        }
        .dm-hero-overlay p {
            margin: 0;
            max-width: 24rem;
            font-size: var(--dlabsos-fs-sm);
            opacity: 0.92;
        }
        .dm-story-text {
            flex: 1;
            min-width: 0;
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-1);
        }
        .dm-story-eyebrow {
            font-size: var(--dlabsos-fs-xs);
            font-weight: 700;
            letter-spacing: 0.05em;
            color: var(--dlabsos-text-muted);
        }
        .dm-story-text h3 {
            margin: 0;
            font-size: var(--dlabsos-fs-lg);
            line-height: 1.25;
        }
        .dm-story-circle {
            flex: 0 0 auto;
            width: 6.75rem;
            height: 6.75rem;
            border-radius: var(--dlabsos-radius-full);
            overflow: hidden;
        }
        .dm-section-bar {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: var(--dlabsos-space-2);
        }
    }
</style>
