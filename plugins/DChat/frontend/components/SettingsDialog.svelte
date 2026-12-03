<script>
    // Only categories the P2P model supports: Profile, Account, Privacy, Notifications, About.
    import { Button, Icon, Muted, Input, SegmentedControl, Textarea, Toggle } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';
    import QRCode from 'qrcode';
    import { onMount } from 'svelte';
    import { shortId } from '../lib/format.js';
    import { scopedT } from '@dlabsos/i18n';
    import { readNotifyPrefs, writeNotifyPrefs } from '../lib/chatNotify.js';
    import { notificationPermission, requestNotificationPermission } from '../notify/messages.js';
    const t = scopedT('dchat');

    export let chat;           // facade (myId, convList)
    export let identity;       // store identity (nickname, delegate, QR nonce)
    export let conversations;  // store conversations (toggleMute)
    export let view;           // copyId
    export let close = () => {};

    $: NAV = [
        { key: 'profile', label: $t('ui.settings.profile'), icon: 'user' },
        { key: 'account', label: $t('ui.settings.account'), icon: 'key-round' },
        { key: 'privacy', label: $t('ui.settings.privacy'), icon: 'shield-check' },
        { key: 'notifications', label: $t('ui.settings.notifications'), icon: 'bell-ring' },
        { key: 'about', label: $t('ui.settings.about'), icon: 'circle-help' },
    ];

    let section = 'profile';
    let qrSvg = '';
    let nicknameInput = identity.nickname;
    let nicknameEdited = false;
    let savingNickname = false;

    async function saveNickname() {
        const val = nicknameInput.trim();
        if (!val || val === identity.nickname) return;
        savingNickname = true;
        try { await identity.updateNickname(val); nicknameEdited = false; }
        finally { savingNickname = false; }
    }

    onMount(() => { if (chat.myId) generateQr(chat.myId); });
    onMount(async () => {
        if (!(await identity.loadDelegate())) return;
        delegateMode = identity.delegateMode;
        about = aboutSaved = identity.delegateAbout;
        delegateProgress = identity.delegateProgress;
        delegateLoaded = true;
    });
    $: if (chat.myId && !qrSvg) generateQr(chat.myId);
    // QR encodes {endpoint_id, nonce}: a short-lived (2 min) daemon nonce verified in real time by the scanning side, proving "just saw this screen".
    async function generateQr(id) {
        try {
            const { nonce } = await identity.issueQrNonce();
            qrSvg = await QRCode.toString(JSON.stringify({ endpoint_id: id, nonce }), { type: 'svg', margin: 0, width: 160 });
        }
        catch (_) { qrSvg = ''; }
    }

    const ABOUT_MAX = 2000;
    let delegateMode = identity.delegateMode;
    let aboutSaved = identity.delegateAbout;
    let about = aboutSaved;
    let savingAbout = false;
    let delegateProgress = identity.delegateProgress;
    // The dialog can open before the store has booted; editing unloaded values would overwrite the saved ones.
    let delegateLoaded = false;
    $: delegateModes = [
        { value: 'off', label: $t('ui.settings.delegateOff') },
        { value: 'away', label: $t('ui.settings.delegateAway') },
        { value: 'always', label: $t('ui.settings.delegateAlways') },
    ];
    async function setDelegateMode(mode) {
        await identity.updateDelegate({ mode });
        delegateMode = identity.delegateMode;
    }
    async function setDelegateProgress(progress) {
        await identity.updateDelegate({ progress });
        delegateProgress = identity.delegateProgress;
    }
    async function saveAbout() {
        savingAbout = true;
        try { if (await identity.updateDelegate({ about })) about = aboutSaved = identity.delegateAbout; }
        finally { savingAbout = false; }
    }

    let notifyPrefs = readNotifyPrefs(localStorage);
    let permission = notificationPermission();

    function setNotifyPref(key, value) {
        writeNotifyPrefs(localStorage, { [key]: value });
        notifyPrefs = readNotifyPrefs(localStorage);
    }
    async function allowNotifications() {
        permission = await requestNotificationPermission();
    }

    function muteAll() {
        for (const c of chat.convList) if (!c.muted) conversations.toggleMute(c);
    }
    function unmuteAll() {
        for (const c of chat.convList) if (c.muted) conversations.toggleMute(c);
    }
</script>

<div class="dlabsos-dialog-frame sd-frame">
    <nav class="sd-nav">
        <div class="sd-nav-head">
            <span class="sd-nav-title">{$t('ui.settings.title')}</span>
            <button class="sd-icon-btn" type="button" aria-label={$t('ui.settings.close')} on:click={() => close()}>
                <Icon name="x" size={16} />
            </button>
        </div>
        <button class="sd-identity" type="button" on:click={() => (section = 'profile')}>
            <PeerSigil id={chat.myId ?? ''} variant="self" size={32} />
            <span class="sd-identity-body">
                <span class="sd-identity-name">{identity.nickname || $t('ui.settings.you')}</span>
            </span>
        </button>
        <div class="sd-nav-list">
            {#each NAV as n (n.key)}
                <button class="sd-nav-item" class:active={section === n.key} type="button" on:click={() => (section = n.key)}>
                    <Icon name={n.icon} size={15} />
                    <span class="sd-nav-label">{n.label}</span>
                </button>
            {/each}
        </div>
    </nav>

    <div class="sd-content">
        {#if section === 'profile'}
            <h3 class="sd-title">{$t('ui.settings.profile')}</h3>
            <div class="sd-profile">
                <PeerSigil id={chat.myId ?? ''} variant="self" size={72} />
                <span class="sd-profile-nickname">{identity.nickname || '—'}</span>
                {#if qrSvg}
                    <div class="sd-qr">{@html qrSvg}</div>
                    <Muted>{$t('ui.settings.qrValid')}</Muted>
                    <Button size="sm" variant="ghost" on:click={() => generateQr(chat.myId)}>
                        <Icon name="rotate-cw" size={14} /> {$t('ui.settings.qrRefresh')}
                    </Button>
                {/if}
                <div class="sd-block">
                    <span class="sd-label">Endpoint ID</span>
                    <div class="sd-id-row">
                        <code class="sd-ticket" title={chat.myId}>{shortId(chat.myId)}</code>
                        <Button size="sm" variant="ghost" on:click={view.copyId}><Icon name="copy" size={14} /> {$t('ui.settings.copy')}</Button>
                    </div>
                    <Muted>{$t('ui.settings.shareId')}</Muted>
                </div>
            </div>

        {:else if section === 'account'}
            <h3 class="sd-title">{$t('ui.settings.account')}</h3>
            <div class="sd-block">
                <span class="sd-label">{$t('ui.settings.nickname')}</span>
                <!-- chrome:false (bare, no core Modal formShell): the form is built here so Enter in the nickname field saves. -->
                <form class="sd-id-row" on:submit|preventDefault={saveNickname}>
                    <Input bind:value={nicknameInput} on:input={() => (nicknameEdited = true)} maxlength={60} placeholder={$t('ui.settings.nickname')} data-autofocus />
                    <Button type="submit" size="sm" variant="primary" disabled={savingNickname || !nicknameInput.trim() || nicknameInput.trim() === identity.nickname}>
                        {savingNickname ? $t('ui.settings.saving') : $t('ui.settings.save')}
                    </Button>
                </form>
                <Muted>{$t('ui.settings.nicknameNote')}</Muted>
            </div>
            <div class="sd-block">
                <span class="sd-label">{$t('ui.settings.idFull')}</span>
                <div class="sd-id-row">
                    <code class="sd-ticket sd-ticket-full" title={chat.myId}>{chat.myId}</code>
                    <Button size="sm" variant="ghost" on:click={view.copyId}><Icon name="copy" size={14} /> {$t('ui.settings.copy')}</Button>
                </div>
            </div>
            <Muted>{$t('ui.settings.identityNote')}</Muted>

        {:else if section === 'privacy'}
            <h3 class="sd-title">{$t('ui.settings.privacy')}</h3>
            <Muted>{$t('ui.settings.privacyBody')}</Muted>
            <div class="sd-block">
                <span class="sd-label">{$t('ui.settings.delegate')}</span>
                {#if delegateLoaded}
                    <SegmentedControl size="sm" options={delegateModes} bind:value={delegateMode} on:change={(e) => setDelegateMode(e.detail)} />
                {/if}
                <Muted>{$t('ui.settings.delegateNote')}</Muted>
            </div>
            <div class="sd-block">
                <span class="sd-label">{$t('ui.settings.delegateAbout')}</span>
                <Textarea bind:value={about} disabled={!delegateLoaded} rows={5} maxlength={ABOUT_MAX} placeholder={$t('ui.settings.delegateAboutHint')} />
                <div class="sd-actions-row">
                    <Button size="sm" variant="primary" disabled={!delegateLoaded || savingAbout || about.trim() === aboutSaved} on:click={saveAbout}>{savingAbout ? $t('ui.settings.saving') : $t('ui.settings.save')}</Button>
                </div>
                <Muted>{$t('ui.settings.delegateAboutNote')}</Muted>
            </div>
            <div class="sd-block">
                <Toggle
                    label={$t('ui.settings.delegateProgress')}
                    checked={delegateProgress}
                    disabled={!delegateLoaded}
                    on:change={(e) => setDelegateProgress(e.target.checked)}
                />
                <Muted>{$t('ui.settings.delegateProgressNote')}</Muted>
            </div>

        {:else if section === 'notifications'}
            <h3 class="sd-title">{$t('ui.settings.notifications')}</h3>
            <div class="sd-block">
                <Toggle
                    checked={notifyPrefs.desktop}
                    label={$t('ui.settings.notifyDesktop')}
                    on:change={(e) => setNotifyPref('desktop', e.target.checked)}
                />
                {#if permission === 'granted'}
                    <Muted>{$t('ui.settings.notifyAllowed')}</Muted>
                {:else if permission === 'denied'}
                    <Muted>{$t('ui.settings.notifyDenied')}</Muted>
                {:else if permission === 'unsupported'}
                    <Muted>{$t('ui.settings.notifyUnsupported')}</Muted>
                {:else}
                    <div class="sd-actions-row">
                        <Button size="sm" variant="primary" on:click={allowNotifications}><Icon name="bell-ring" size={14} /> {$t('ui.settings.notifyAllow')}</Button>
                    </div>
                    <Muted>{$t('ui.settings.notifyAsk')}</Muted>
                {/if}
            </div>
            <div class="sd-block">
                <Toggle
                    checked={notifyPrefs.sound}
                    label={$t('ui.settings.notifySound')}
                    on:change={(e) => setNotifyPref('sound', e.target.checked)}
                />
            </div>
            <div class="sd-block">
                <Toggle
                    checked={notifyPrefs.preview}
                    label={$t('ui.settings.notifyPreview')}
                    on:change={(e) => setNotifyPref('preview', e.target.checked)}
                />
                <Muted>{$t('ui.settings.notifyPreviewNote')}</Muted>
            </div>
            <Muted>{$t('ui.settings.mutedCount', { muted: chat.convList.filter((c) => c.muted).length, total: chat.convList.length })}</Muted>
            <div class="sd-actions-row">
                <Button size="sm" variant="ghost" on:click={muteAll}><Icon name="bell-off" size={14} /> {$t('ui.settings.muteAll')}</Button>
                <Button size="sm" variant="ghost" on:click={unmuteAll}><Icon name="bell-ring" size={14} /> {$t('ui.settings.unmuteAll')}</Button>
            </div>

        {:else}
            <h3 class="sd-title">{$t('ui.settings.about')}</h3>
            <Muted>{$t('ui.settings.aboutBody')}</Muted>
        {/if}
    </div>
</div>

<style>
    @layer dlabsos.components {
        .sd-frame {
            width: 34rem; height: 26rem; display: flex; overflow: hidden;
            background: var(--dlabsos-panel-bg); border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-lg); box-shadow: var(--dlabsos-shadow-lg);
        }
        .sd-nav {
            width: 12rem; flex-shrink: 0; display: flex; flex-direction: column; gap: var(--dlabsos-space-2);
            padding: var(--dlabsos-space-3); border-right: 1px solid var(--dlabsos-surface-border); overflow-y: auto;
        }
        .sd-nav-head { display: flex; align-items: center; justify-content: space-between; }
        .sd-nav-title { font-weight: 700; font-size: 1.05rem; }
        .sd-icon-btn {
            border: none; background: transparent; color: var(--dlabsos-text-muted); cursor: pointer;
            display: grid; place-items: center; padding: 0.25rem; border-radius: var(--dlabsos-radius-full);
        }
        .sd-icon-btn:hover { background: var(--dlabsos-surface-soft); color: var(--dlabsos-text); }
        .sd-identity {
            display: flex; align-items: center; gap: var(--dlabsos-space-2); width: 100%; border: none;
            background: transparent; padding: var(--dlabsos-space-2); border-radius: var(--dlabsos-radius-md);
            cursor: pointer; text-align: left; color: inherit;
        }
        .sd-identity:hover { background: var(--dlabsos-surface-soft); }
        .sd-identity-body { display: flex; flex-direction: column; min-width: 0; }
        .sd-identity-name { font-weight: 600; }
        .sd-nav-list { display: flex; flex-direction: column; gap: 1px; overflow-y: auto; }
        .sd-nav-item {
            display: flex; align-items: center; gap: var(--dlabsos-space-2); width: 100%; border: none;
            background: transparent; padding: 0.4rem var(--dlabsos-space-2); border-radius: var(--dlabsos-radius-md);
            cursor: pointer; text-align: left; color: var(--dlabsos-text-muted); font-size: 0.85rem;
        }
        .sd-nav-item:hover { background: var(--dlabsos-surface-soft); color: var(--dlabsos-text); }
        .sd-nav-item.active { background: rgb(var(--dlabsos-blue-rgb) / 0.15); color: var(--dlabsos-blue); font-weight: 600; }
        .sd-nav-label { flex: 1; }
        .sd-content { flex: 1; padding: var(--dlabsos-space-4); overflow-y: auto; display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
        .sd-title { margin: 0; font-size: 1.1rem; font-weight: 700; }
        .sd-profile { display: flex; flex-direction: column; align-items: center; gap: var(--dlabsos-space-2); text-align: center; }
        .sd-profile-nickname { font-size: 1.05rem; font-weight: 700; }
        /* #fff: QR background must be white for scanners (not theme-aware). */
        .sd-qr { padding: var(--dlabsos-space-2); background: #fff; border-radius: var(--dlabsos-radius-md); }
        .sd-block { display: flex; flex-direction: column; align-items: flex-start; gap: var(--dlabsos-space-1); width: 100%; }
        .sd-label { font-size: 0.75rem; font-weight: 700; color: var(--dlabsos-text-muted); text-transform: uppercase; }
        .sd-id-row { margin: 0; display: flex; align-items: center; gap: var(--dlabsos-space-2); width: 100%; }
        .sd-ticket {
            font-family: monospace; font-size: 0.85rem; flex: 1; padding: 0.3rem 0.5rem;
            border-radius: var(--dlabsos-radius-sm); background: var(--dlabsos-surface-soft); overflow-wrap: anywhere;
        }
        .sd-ticket-full { font-size: 0.75rem; }
        .sd-actions-row { display: flex; gap: var(--dlabsos-space-2); }
    }
</style>
