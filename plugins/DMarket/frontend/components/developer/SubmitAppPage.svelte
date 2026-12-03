<!-- Publisher App Submission: pick a locally installed self-built plugin (auto-packed via PluginPackager) or upload .zip, set pricing, and submit. -->
<script>
    import { onMount } from 'svelte';
    import {
        PageHeader, Stack, Button, Card, Field, Input, Select, Textarea,
        FileDropzone, Badge, Muted, SectionTitle, EmptyState, SettingsList, Row,
        SegmentedControl, StatusText, Alert,
    } from '@dlabsos/ui';
    import { scopedT } from '@dlabsos/i18n';
    import { useDmarket } from '../../context.js';
    import StoreProfileDialog from '../storefront/StoreProfileDialog.svelte';

    const { ctx, store } = useDmarket();
    const t = scopedT('dmarket');

    let mode = $state('local');
    let selectedSlug = $state('');
    let pricingMode = $state('free');
    let priceAnnual = $state('250000');
    let priceLifetime = $state('');
    let targetSigner = $state('');

    let productId = $state('plugin:');
    let displayName = $state('');
    let category = $state('development');
    let tagline = $state('');
    let description = $state('');
    let artifactFile = $state(null);

    const CATEGORY_OPTIONS = $derived([
        { value: 'development', label: $t('cat.development') },
        { value: 'productivity', label: $t('cat.productivity') },
        { value: 'communication', label: $t('cat.communication') },
        { value: 'utilities', label: $t('cat.utilities') },
        { value: 'operations', label: $t('cat.operations') },
        { value: 'system', label: $t('cat.system') },
    ]);

    const MODE_OPTIONS = $derived([
        { value: 'local', label: $t('submit.modeLocal') },
        { value: 'zip', label: $t('submit.modeZip') },
    ]);

    const PRICING_OPTIONS = $derived([
        { value: 'free', label: $t('submit.free') },
        { value: 'paid', label: $t('submit.paid') },
    ]);

    const selectedPlugin = $derived(
        store.localPlugins.find((p) => p.slug === selectedSlug) ?? null,
    );
    const signerValid = $derived(!targetSigner.trim() || /^[0-9a-f]{64}$/.test(targetSigner.trim()));

    onMount(() => {
        if (!store.ownProfile) store.loadStores();
        store.loadLocalPlugins();
        store.loadSubmissions();
    });

    function openProfileSetup() {
        ctx.ui.dialog({
            title: store.ownProfile ? $t('stores.editProfile') : $t('stores.createProfile'),
            component: StoreProfileDialog,
            props: { store },
        });
    }

    function selectPlugin(plugin) {
        selectedSlug = plugin.slug;
        productId = plugin.product_id;
        displayName = plugin.name;
        category = plugin.category;
        const desc = plugin.description || plugin.name;
        tagline = desc.slice(0, 180);
        description = desc;
    }

    function onFiles(e) {
        const list = e.detail;
        if (list && list.length > 0) {
            artifactFile = list[0];
        }
    }

    async function handleSubmit() {
        if (!store.ownProfile) return;

        const fd = new FormData();
        fd.append('publisher_name', store.ownProfile.display_name);
        if (targetSigner.trim()) fd.append('target_signer_endpoint_id', targetSigner.trim());

        const annual = pricingMode === 'free' ? 0 : (parseInt(priceAnnual || '0', 10) || 0);
        fd.append('price_annual_idr', String(annual));
        if (pricingMode === 'paid' && priceLifetime !== null && priceLifetime !== '') {
            fd.append('price_lifetime_idr', String(parseInt(priceLifetime, 10) || 0));
        }

        if (mode === 'local' && selectedPlugin) {
            fd.append('local_plugin_slug', selectedPlugin.slug);
            if (displayName.trim()) fd.append('display_name', displayName.trim());
            if (category) fd.append('category', category);
            if (tagline.trim()) fd.append('tagline', tagline.trim());
            if (description.trim()) fd.append('description', description.trim());
        } else {
            fd.append('product_id', productId.trim());
            fd.append('display_name', displayName.trim());
            fd.append('category', category);
            fd.append('tagline', tagline.trim());
            fd.append('description', description.trim());
            if (artifactFile) fd.append('artifact', artifactFile);
        }

        const created = await store.submitApp(fd);
        if (created) {
            selectedSlug = '';
            productId = 'plugin:';
            displayName = '';
            tagline = '';
            description = '';
            artifactFile = null;
            store.loadLocalPlugins();
        }
    }

    const canSubmit = $derived(
        !store.submittingApp
        && !!store.ownProfile
        && signerValid
        && (mode === 'local'
            ? !!selectedPlugin
            : !!displayName.trim() && !!tagline.trim() && !!artifactFile),
    );

    function statusVariant(status) {
        if (status === 'published' || status === 'approved') return 'accent';
        if (status === 'rejected') return 'danger';
        if (status === 'changes_requested') return 'warn';
        return 'neutral';
    }
</script>

<PageHeader title={$t('submit.title')} nav={false}>
    <svelte:fragment slot="actions">
        <SegmentedControl options={MODE_OPTIONS} bind:value={mode} />
        <Button icon="rotate-cw" iconOnly variant="secondary" on:click={() => { store.loadLocalPlugins(); store.loadSubmissions(); }} />
    </svelte:fragment>
</PageHeader>

<Stack gap={4} class="dm-submit-wrap">
    <Muted as="p" text={$t('submit.subtitle')} />

    {#if !store.ownProfile}
        <Alert variant="warn" title={$t('submit.profileRequiredTitle')}>
            <div class="dm-alert-content">
                <span>{$t('submit.profileRequiredDesc')}</span>
                <Button variant="primary" on:click={openProfileSetup}>
                    {$t('stores.createProfile')}
                </Button>
            </div>
        </Alert>
    {:else}
        <SettingsList>
            <Row
                icon="store"
                iconTint="blue"
                title={store.ownProfile.display_name}
                description={store.ownProfile.description || $t('submit.publishingAs')}
            >
                <Button slot="trailing" variant="secondary" on:click={openProfileSetup}>
                    {$t('stores.editProfile')}
                </Button>
            </Row>
        </SettingsList>
    {/if}

    {#if store.ownProfile && mode === 'local'}
        <SectionTitle text={$t('submit.pickLocal')} />
        {#if store.localPlugins.length === 0 && !store.loadingLocalPlugins}
            <EmptyState icon="package" title={$t('submit.noLocalPlugins')} />
        {:else}
            <SettingsList>
                {#each store.localPlugins as p (p.slug)}
                    <Row
                        interactive
                        icon={p.icon || 'package'}
                        iconTint={selectedSlug === p.slug ? 'blue' : 'gray'}
                        title={p.name}
                        description={p.description || p.product_id}
                        value={selectedSlug === p.slug ? '✓' : `v${p.version}`}
                        on:click={() => selectPlugin(p)}
                    >
                        <svelte:fragment slot="badges">
                            <Badge variant="neutral" text={p.category} />
                            {#if p.latest_status}
                                <Badge variant={statusVariant(p.latest_status)} text={p.latest_status} />
                            {/if}
                        </svelte:fragment>
                    </Row>
                {/each}
            </SettingsList>
        {/if}

        {#if selectedPlugin}
            <Card title={`${selectedPlugin.name} (v${selectedPlugin.version})`}>
                <div class="dm-submit-form">
                    <Field label={$t('submit.pricing')}>
                        <SegmentedControl options={PRICING_OPTIONS} bind:value={pricingMode} />
                    </Field>

                    {#if pricingMode === 'paid'}
                        <div class="dm-form-row">
                            <Field label={$t('submit.priceAnnual')} forId="dm-sub-pa">
                                <Input id="dm-sub-pa" type="number" bind:value={priceAnnual} />
                            </Field>
                            <Field label={$t('submit.priceLifetime')} forId="dm-sub-pl">
                                <Input id="dm-sub-pl" type="number" bind:value={priceLifetime} placeholder={$t('submit.priceLifetimeHint')} />
                            </Field>
                        </div>
                    {/if}

                    <details class="dm-advanced">
                        <summary>{$t('submit.advanced')}</summary>
                        <div class="dm-advanced-body">
                            <div class="dm-form-row">
                                <Field label={$t('submit.displayName')} forId="dm-sub-name">
                                    <Input id="dm-sub-name" bind:value={displayName} />
                                </Field>
                                <Field label={$t('submit.category')} forId="dm-sub-cat">
                                    <Select id="dm-sub-cat" bind:value={category} options={CATEGORY_OPTIONS} />
                                </Field>
                            </div>
                            <Field label={$t('submit.tagline')} forId="dm-sub-tag">
                                <Input id="dm-sub-tag" bind:value={tagline} />
                            </Field>
                            <Field label={$t('submit.description')} forId="dm-sub-desc">
                                <Textarea id="dm-sub-desc" rows={3} bind:value={description} />
                            </Field>
                            <Field label={$t('submit.targetSigner')} hint={$t('submit.localReviewHint')} forId="dm-sub-signer">
                                <Input id="dm-sub-signer" bind:value={targetSigner} invalid={!signerValid} placeholder="64 hex endpoint id" />
                            </Field>
                        </div>
                    </details>

                    <div class="dm-submit-actions">
                        <Button variant="primary" loading={store.submittingApp} disabled={!canSubmit} on:click={handleSubmit}>
                            {$t('submit.send')}
                        </Button>
                    </div>
                </div>
            </Card>
        {/if}
    {:else if store.ownProfile}
        <Card>
            <div class="dm-submit-form">
                <Field label={$t('submit.productId')} forId="dm-sub-pid" hint={$t('submit.productIdHint')}>
                    <Input id="dm-sub-pid" bind:value={productId} placeholder="plugin:my-app" />
                </Field>

                <div class="dm-form-row">
                    <Field label={$t('submit.displayName')} forId="dm-sub-name-z">
                        <Input id="dm-sub-name-z" bind:value={displayName} placeholder={$t('submit.displayNamePlaceholder')} />
                    </Field>
                    <Field label={$t('submit.category')} forId="dm-sub-cat-z">
                        <Select id="dm-sub-cat-z" bind:value={category} options={CATEGORY_OPTIONS} />
                    </Field>
                </div>

                <Field label={$t('submit.tagline')} forId="dm-sub-tag-z">
                    <Input id="dm-sub-tag-z" bind:value={tagline} />
                </Field>

                <Field label={$t('submit.description')} forId="dm-sub-desc-z">
                    <Textarea id="dm-sub-desc-z" rows={3} bind:value={description} />
                </Field>

                <div class="dm-form-row">
                    <Field label={$t('submit.pricing')}>
                        <SegmentedControl options={PRICING_OPTIONS} bind:value={pricingMode} />
                    </Field>
                    {#if pricingMode === 'paid'}
                        <Field label={$t('submit.priceAnnual')} forId="dm-sub-pa-z">
                            <Input id="dm-sub-pa-z" type="number" bind:value={priceAnnual} />
                        </Field>
                    {/if}
                </div>

                <Field label={$t('submit.targetSigner')} hint={$t('submit.localReviewHint')} forId="dm-sub-signer-z">
                    <Input id="dm-sub-signer-z" bind:value={targetSigner} invalid={!signerValid} placeholder="64 hex endpoint id" />
                </Field>

                <Field label={$t('submit.artifact')}>
                    <FileDropzone accept=".zip" label={artifactFile ? artifactFile.name : $t('submit.artifact')} on:files={onFiles} />
                </Field>

                <div class="dm-submit-actions">
                    <Button variant="primary" loading={store.submittingApp} disabled={!canSubmit} on:click={handleSubmit}>
                        {$t('submit.send')}
                    </Button>
                </div>
            </div>
        </Card>
    {/if}

    <SectionTitle text={$t('submit.mySubmissions')} />
    {#if store.submissions.length === 0}
        <EmptyState icon="upload-cloud" title={$t('submit.empty')} description={$t('submit.subtitle')} />
    {:else}
        <SettingsList>
            {#each store.submissions as sub (sub.submission_id)}
                <Row
                    icon={sub.icon || 'package'}
                    iconTint="blue"
                    title={sub.display_name}
                    description={`${sub.product_id} · ${(sub.price_annual_idr ?? 0) === 0 ? $t('submit.free') : `Rp ${(sub.price_annual_idr ?? 0).toLocaleString('id-ID')}/thn`} · ${$t(`submit.delivery.${sub.delivery ?? 'local'}`)}`}
                >
                    <svelte:fragment slot="badges">
                        <Badge variant={statusVariant(sub.status)} text={sub.status} />
                    </svelte:fragment>
                    <svelte:fragment slot="meta">
                        {#if sub.reviewer_note}
                            <Muted text={$t('submit.reviewerNote', { note: sub.reviewer_note })} />
                        {/if}
                    </svelte:fragment>
                    <svelte:fragment slot="trailing">
                        {#if sub.delivery === 'failed'}
                            <Button on:click={() => store.resendSubmission(sub.submission_id)}>{$t('submit.resend')}</Button>
                        {/if}
                    </svelte:fragment>
                </Row>
            {/each}
        </SettingsList>
    {/if}
</Stack>

<style>
    @layer dlabsos.components {
        .dm-alert-content {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: var(--dlabsos-space-3);
            flex-wrap: wrap;
        }
        :global(.dm-submit-wrap) {
            max-width: 48rem;
        }
        .dm-submit-form {
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-3);
        }
        .dm-form-row {
            display: grid;
            grid-template-columns: repeat(auto-fit, minmax(12rem, 1fr));
            gap: var(--dlabsos-space-3);
        }
        .dm-advanced summary {
            cursor: pointer;
            font-size: var(--dlabsos-fs-sm);
            color: var(--dlabsos-text-muted);
        }
        .dm-advanced-body {
            display: flex;
            flex-direction: column;
            gap: var(--dlabsos-space-3);
            margin-top: var(--dlabsos-space-3);
        }
        .dm-submit-actions {
            display: flex;
            justify-content: flex-end;
        }
    }
</style>
