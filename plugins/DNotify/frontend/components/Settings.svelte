<script>
    import { onMount } from 'svelte';
    import { SettingsList, Row, Toggle, Input, Button, SectionTitle } from '@dlabsos/ui';

    export let ctx;

    const t = ctx.t;
    const center = ctx.notify.center;

    let prefs = null;
    let osStatus = null;
    let packages = [];
    let permission = ctx.notify.permission();

    async function save(changes) {
        try {
            prefs = await center.setPrefs(changes);
        } catch (err) {
            ctx.ui.toast({ message: err.message, variant: 'danger' });
        }
    }

    const pkg = (slug) => prefs?.packages?.[slug] ?? {};

    async function askPermission() {
        permission = await ctx.notify.requestPermission();
    }

    async function sendTest() {
        await ctx.notify.send({ kind: 'test', title: $t('test.title'), body: $t('test.body'), intent: { slug: 'dnotify' } });
    }

    onMount(async () => {
        prefs = await center.prefs();
        try { osStatus = await center.osStatus(); } catch { osStatus = null; }
        try {
            packages = (await ctx.api.sdk('packages')).filter((p) => p.slug !== 'dnotify');
        } catch { packages = []; }
    });
</script>

{#if prefs}
    <div class="dn-settings">
        <SectionTitle>{$t('settings.delivery')}</SectionTitle>
        <SettingsList>
            <Row title={$t('settings.toast')} description={$t('settings.toastHint')}>
                <Toggle slot="trailing" checked={prefs.toast} on:change={(e) => save({ toast: e.target.checked })} />
            </Row>
            <Row title={$t('settings.os')} description={$t('settings.osHint')}>
                <Toggle slot="trailing" checked={prefs.os} on:change={(e) => save({ os: e.target.checked })} />
            </Row>
            <Row title={$t('settings.sound')}>
                <Toggle slot="trailing" checked={prefs.sound} on:change={(e) => save({ sound: e.target.checked })} />
            </Row>
            <Row title={$t('settings.permission')} description={$t(`settings.permission.${permission}`)}>
                <svelte:fragment slot="trailing">
                    {#if permission === 'default'}<Button size="sm" on:click={askPermission}>{$t('settings.allow')}</Button>{/if}
                </svelte:fragment>
            </Row>
            {#if osStatus}
                <Row
                    title={$t('settings.osDaemon')}
                    description={osStatus.daemon_running && osStatus.available
                        ? $t('settings.osDaemon.active', { os: osStatus.os, driver: osStatus.driver ?? 'native' })
                        : $t('settings.osDaemon.offline')}
                />
            {/if}
            <Row title={$t('settings.test')}>
                <Button slot="trailing" size="sm" on:click={sendTest}>{$t('settings.send')}</Button>
            </Row>
        </SettingsList>

        <SectionTitle>{$t('settings.dnd')}</SectionTitle>
        <SettingsList>
            <Row title={$t('settings.dndOn')} description={$t('settings.dndHint')}>
                <Toggle slot="trailing" checked={prefs.dnd.manual} on:change={(e) => save({ dnd: { manual: e.target.checked } })} />
            </Row>
            <Row title={$t('settings.dndSchedule')} description={$t('settings.dndScheduleHint')}>
                <Toggle slot="trailing" checked={prefs.dnd.schedule.enabled} on:change={(e) => save({ dnd: { schedule: { enabled: e.target.checked } } })} />
            </Row>
            <Row title={$t('settings.dndFrom')}>
                <Input slot="trailing" size="sm" type="time" value={prefs.dnd.schedule.from} disabled={!prefs.dnd.schedule.enabled} on:change={(e) => e.target.value && save({ dnd: { schedule: { from: e.target.value } } })} />
            </Row>
            <Row title={$t('settings.dndTo')}>
                <Input slot="trailing" size="sm" type="time" value={prefs.dnd.schedule.to} disabled={!prefs.dnd.schedule.enabled} on:change={(e) => e.target.value && save({ dnd: { schedule: { to: e.target.value } } })} />
            </Row>
            <Row title={$t('settings.allowHigh')} description={$t('settings.allowHighHint')}>
                <Toggle slot="trailing" checked={prefs.dnd.allow_high} on:change={(e) => save({ dnd: { allow_high: e.target.checked } })} />
            </Row>
        </SettingsList>

        <SectionTitle>{$t('settings.packages')}</SectionTitle>
        <SettingsList>
            {#each packages as p (p.slug)}
                <Row icon={p.icon ?? 'app-window'} title={p.name ?? p.slug}>
                    <div slot="trailing" class="dn-pkg">
                        <Toggle checked={pkg(p.slug).enabled !== false} on:change={(e) => save({ packages: { [p.slug]: { enabled: e.target.checked } } })}>{$t('settings.on')}</Toggle>
                        <Toggle checked={pkg(p.slug).os !== false} disabled={pkg(p.slug).enabled === false} on:change={(e) => save({ packages: { [p.slug]: { os: e.target.checked } } })}>{$t('settings.osShort')}</Toggle>
                        <Toggle checked={pkg(p.slug).sound !== false} disabled={pkg(p.slug).enabled === false} on:change={(e) => save({ packages: { [p.slug]: { sound: e.target.checked } } })}>{$t('settings.soundShort')}</Toggle>
                    </div>
                </Row>
            {/each}
        </SettingsList>
    </div>
{/if}

<style>
    .dn-settings { padding: var(--dlabsos-space-3, 0.75rem); overflow: auto; height: 100%; }
    .dn-pkg { display: flex; gap: var(--dlabsos-space-3, 0.75rem); }
</style>
