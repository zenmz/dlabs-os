<!--
  Keadaan pembaruan node. Tiap baris = satu clone git (repo core, plus paket yang punya
  repo sendiri). Yang DILEWATI disebutkan berikut alasannya, bukan disembunyikan: alasan
  paling sering — "ada perubahan yang belum di-commit" — justru keadaan normal di mesin
  tempat orang bekerja, dan menyembunyikannya membuat orang menyimpulkan updater-nya mati.
-->
<script>
    import { onMount } from 'svelte';
    import { scopedT } from '@dlabsos/i18n';
    import { SettingsList, Row, Button, Badge, EmptyState, Spinner, Alert, Toolbar } from '@dlabsos/ui';

    export let api;

    const t = scopedT('dsystem');

    let loading = true;
    let checking = false;
    let applying = false;
    let error = '';
    let repos = [];
    let lastRun = null;

    onMount(load);

    // Pemuatan awal TIDAK menjangkau jaringan — ia menjawab dari ref yang sudah ditarik
    // pemeriksaan/unit terjadwal sebelumnya. Memeriksa ke remote adalah aksi tersendiri
    // karena `git fetch` dua puluhan repo memakan puluhan detik.
    async function load(fromRemote = false) {
        if (fromRemote) checking = true;
        else loading = true;
        error = '';
        try {
            const data = fromRemote ? await api.checkUpdates() : await api.getUpdates();
            repos = data.repos ?? [];
            lastRun = data.last_run ?? null;
        } catch (e) {
            error = e.message;
        } finally {
            loading = false;
            checking = false;
        }
    }

    async function apply() {
        applying = true;
        error = '';
        try {
            const res = await api.applyUpdates();
            if (!res.ok) error = res.output;
            await load(true);
        } catch (e) {
            error = e.message;
        } finally {
            applying = false;
        }
    }

    function variant(state) {
        if (state === 'behind') return 'warning';
        if (state === 'skipped') return 'danger';
        return 'success';
    }

    $: behind = repos.filter((r) => r.state === 'behind');
</script>

<header class="dsys-header"><h2>{$t('nav.updates')}</h2></header>

{#if error}<Alert variant="danger">{error}</Alert>{/if}

{#if loading}
    <Spinner />
{:else if repos.length === 0}
    <EmptyState title={$t('updates.noRepos')} description={$t('updates.noReposDescription')} />
{:else}
    <Toolbar>
        <Button on:click={() => load(true)} disabled={applying || checking}>
            {checking ? $t('updates.checking') : $t('updates.recheck')}
        </Button>
        <Button variant="primary" on:click={apply} disabled={applying || checking || behind.length === 0}>
            {applying ? $t('updates.applying') : $t('updates.apply', { count: behind.length })}
        </Button>
    </Toolbar>

    <SettingsList>
        {#each repos as repo (repo.name)}
            <Row title={repo.name} description={repo.reason ?? repo.incoming.join(' · ')}>
                <svelte:fragment slot="trailing">
                    <Badge variant={variant(repo.state)}>
                        {repo.state === 'behind'
                            ? $t('updates.behind', { count: repo.behind })
                            : $t(`updates.state.${repo.state}`)}
                    </Badge>
                </svelte:fragment>
            </Row>
        {/each}
    </SettingsList>

    <p class="dsys-updates-last">{$t('updates.staleHint')}</p>

    {#if lastRun}
        <p class="dsys-updates-last">{$t('updates.lastRun', { at: lastRun.at })}</p>
    {/if}
{/if}

<style>
    .dsys-updates-last {
        margin-top: 1rem;
        color: var(--dlabsos-text-muted);
        font-size: 0.85rem;
    }
</style>
