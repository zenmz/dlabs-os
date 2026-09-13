<!--
  Keadaan pembaruan node. Satu baris = satu clone git (repo core, plus paket yang punya
  repo sendiri).

  Barisnya digambar DULU dari daftar repo — yang tak menyentuh git sama sekali — lalu tiap
  baris menanyakan keadaannya sendiri dan memutar ikonnya sampai jawabannya datang. Satu
  permintaan untuk semuanya berarti layar kosong selama `git fetch` dua puluhan repo, dan
  itu puluhan detik memandangi satu spinner tanpa tahu sudah sampai mana.

  Yang DILEWATI disebutkan berikut alasannya, bukan disembunyikan: alasan paling sering —
  "ada perubahan yang belum di-commit" — justru keadaan normal di mesin tempat orang
  bekerja, dan menyembunyikannya membuat orang menyimpulkan updater-nya mati.
-->
<script>
    import { onMount } from 'svelte';
    import { scopedT } from '@dlabsos/i18n';
    import { SettingsList, Row, Toggle, Table, Button, Badge, EmptyState, Spinner, Alert, Toolbar } from '@dlabsos/ui';

    export let api;

    const t = scopedT('dsystem');

    let loading = true;
    let applying = false;
    let error = '';
    let repos = [];
    let auto = true;
    let lastRun = null;

    $: columns = [
        { key: 'name', label: $t('updates.columnRepo') },
        { key: 'state', label: $t('updates.columnState') },
        { key: 'detail', label: $t('updates.columnDetail') },
    ];

    $: behind = repos.filter((r) => r.status?.state === 'behind');
    $: checking = repos.some((r) => !r.status && !r.error);

    onMount(load);

    async function load() {
        loading = true;
        error = '';
        try {
            const data = await api.getUpdates();
            auto = data.auto;
            lastRun = data.last_run ?? null;
            repos = (data.repos ?? []).map((r) => ({ ...r, status: null, error: '' }));
        } catch (e) {
            error = e.message;
            return;
        } finally {
            loading = false;
        }
        checkAll();
    }

    /**
     * Semua baris dilepas sekaligus; yang menahan hanya jumlah worker, dan tiap jawaban
     * mendarat di barisnya sendiri begitu datang. Satu baris gagal = satu baris bertanda
     * gagal, bukan seluruh layar.
     */
    function checkAll() {
        repos = repos.map((r) => ({ ...r, status: null, error: '' }));
        for (const repo of repos) {
            api.getUpdateRepo(repo.name)
                .then((status) => patch(repo.name, { status }))
                .catch((e) => patch(repo.name, { error: e.message }));
        }
    }

    function patch(name, fields) {
        repos = repos.map((r) => (r.name === name ? { ...r, ...fields } : r));
    }

    async function apply() {
        applying = true;
        error = '';
        try {
            const res = await api.applyUpdates();
            if (!res.ok) error = res.output;
            await load();
        } catch (e) {
            error = e.message;
        } finally {
            applying = false;
        }
    }

    async function toggleAuto(next) {
        try {
            const res = await api.setUpdateAuto(next);
            auto = res.auto;
        } catch (e) {
            error = e.message;
            auto = !next; // saklar di layar tak boleh menunjukkan keadaan yang gagal disimpan
        }
    }

    function variant(state) {
        if (state === 'behind') return 'warning';
        if (state === 'skipped') return 'danger';
        return 'success';
    }

    function detail(repo) {
        if (repo.error) return repo.error;
        return repo.status?.reason ?? repo.status?.incoming?.join(' · ') ?? '';
    }
</script>

<header class="dsys-header"><h2>{$t('nav.updates')}</h2></header>

{#if error}<Alert variant="danger">{error}</Alert>{/if}

<SettingsList>
    <Row title={$t('updates.autoTitle')} description={$t('updates.autoDescription')}>
        <svelte:fragment slot="trailing">
            <Toggle checked={auto} on:change={(e) => toggleAuto(e.target.checked)} />
        </svelte:fragment>
    </Row>
</SettingsList>

{#if loading}
    <Spinner />
{:else if repos.length === 0}
    <EmptyState title={$t('updates.noRepos')} description={$t('updates.noReposDescription')} />
{:else}
    <Toolbar>
        <Button on:click={checkAll} disabled={applying || checking}>{$t('updates.recheck')}</Button>
        <Button variant="primary" on:click={apply} disabled={applying || behind.length === 0}>
            {applying ? $t('updates.applying') : $t('updates.apply', { count: behind.length })}
        </Button>
    </Toolbar>

    <Table {columns} rows={repos}>
        <svelte:fragment slot="cell" let:row let:column>
            {#if column.key === 'name'}
                <code>{row.name}</code>
            {:else if column.key === 'state'}
                {#if row.error}
                    <Badge variant="danger">{$t('updates.checkFailed')}</Badge>
                {:else if !row.status}
                    <Spinner size={14} />
                {:else if row.status.state === 'behind'}
                    <Badge variant="warning">{$t('updates.behind', { count: row.status.behind })}</Badge>
                {:else}
                    <Badge variant={variant(row.status.state)}>{$t(`updates.state.${row.status.state}`)}</Badge>
                {/if}
            {:else}
                <span class="dsys-updates-detail">{detail(row)}</span>
            {/if}
        </svelte:fragment>
    </Table>

    {#if lastRun}
        <p class="dsys-updates-last">{$t('updates.lastRun', { at: lastRun.at })}</p>
    {/if}
{/if}

<style>
    .dsys-updates-detail {
        color: var(--dlabsos-text-muted);
    }

    .dsys-updates-last {
        margin-top: 1rem;
        color: var(--dlabsos-text-muted);
        font-size: 0.85rem;
    }
</style>
