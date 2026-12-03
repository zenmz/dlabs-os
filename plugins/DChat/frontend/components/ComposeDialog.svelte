<script>
    // "New chat" flow: pick a contact, create a group (members → name), or add a contact. Rendered via ctx.ui.dialog({ chrome:false });
    // stores arrive via props (useDchat context does not reach the portal).
    import { Button, Input, Icon, Muted, List, Row } from '@dlabsos/ui';
    import PeerSigil from './PeerSigil.svelte';
    import jsQR from 'jsqr';
    import { shortId } from '../lib/format.js';
    import { scopedT } from '@dlabsos/i18n';
    const t = scopedT('dchat');

    export let chat;        // facade (read: contacts, convList)
    export let contacts;    // store contacts (startDirect)
    export let view;
    export let toast = () => {};
    export let close = () => {};

    let step = 'root'; // 'root' | 'addContact' | 'group-members' | 'group-name'
    let query = '';
    let picked = new Set();
    let groupTitle = '';
    let qrFileInput;
    let qrDecoding = false;
    let qrError = '';

    $: filteredContacts = query.trim()
        ? chat.contacts.filter((c) => (c.name || c.endpoint_id).toLowerCase().includes(query.trim().toLowerCase()))
        : chat.contacts;

    async function openContact(c) {
        let conv = chat.convList.find((x) => x.cid === c.endpoint_id);
        if (!conv) conv = await contacts.startDirect(c.endpoint_id);
        if (conv) await view.selectConversation(conv);
        close();
    }

    function goAddContact() {
        step = 'addContact';
        view.loadNearby();
    }

    function goGroupMembers() {
        if (chat.contacts.length === 0) {
            toast({ message: $t('ui.compose.needContact'), variant: 'warn' });
            return;
        }
        picked = new Set();
        query = '';
        step = 'group-members';
    }

    function toggleMember(id) {
        const next = new Set(picked);
        next.has(id) ? next.delete(id) : next.add(id);
        picked = next;
    }

    function goGroupName() {
        if (picked.size === 0) return;
        groupTitle = '';
        step = 'group-name';
    }

    async function submitGroup() {
        const title = groupTitle.trim();
        if (!title) return;
        await view.createGroup({ title, members: [...picked] });
        close();
    }

    async function submitAddContact() {
        const ok = await view.addContact();
        if (ok) close();
    }

    async function decodeQrImage(file) {
        if (!file) return;
        qrError = '';
        qrDecoding = true;
        try {
            const bitmap = await createImageBitmap(file);
            const canvas = document.createElement('canvas');
            canvas.width = bitmap.width;
            canvas.height = bitmap.height;
            const ctx = canvas.getContext('2d');
            ctx.drawImage(bitmap, 0, 0);
            const imgData = ctx.getImageData(0, 0, canvas.width, canvas.height);
            const code = jsQR(imgData.data, imgData.width, imgData.height);
            if (!code) { qrError = $t('ui.compose.qrUnreadable'); return; }
            let payload;
            try { payload = JSON.parse(code.data); } catch (_) { payload = null; }
            if (!payload?.endpoint_id || !payload?.nonce) {
                qrError = $t('ui.compose.qrNotContact');
                return;
            }
            const ok = await view.addFromQr(payload);
            if (ok) close();
            else qrError = view.addError || $t('ui.compose.qrAddFailed');
        }
        catch (_) { qrError = $t('ui.compose.imgFailed'); }
        finally { qrDecoding = false; }
    }
    function onQrFile(e) {
        const file = e.target.files?.[0];
        e.target.value = '';
        decodeQrImage(file);
    }
    function onQrPaste(e) {
        const item = [...(e.clipboardData?.items || [])].find((i) => i.type.startsWith('image/'));
        if (item) decodeQrImage(item.getAsFile());
    }

    function back() {
        step = step === 'group-name' ? 'group-members' : 'root';
    }
</script>

<div class="dlabsos-dialog-frame cd-frame">
    <div class="cd-header">
        {#if step !== 'root'}
            <button class="cd-icon-btn" type="button" aria-label={$t('ui.compose.back')} on:click={back}>
                <Icon name="chevron-left" size={18} />
            </button>
        {/if}
        <span class="cd-title">
            {#if step === 'root'}{$t('ui.compose.titleRoot')}
            {:else if step === 'addContact'}{$t('ui.compose.titleAdd')}
            {:else if step === 'group-members'}{$t('ui.compose.titleMembers', { n: picked.size })}
            {:else}{$t('ui.compose.titleGroup')}{/if}
        </span>
        {#if step === 'group-members'}
            <Button size="sm" variant="primary" disabled={picked.size === 0} on:click={goGroupName}>{$t('ui.compose.next')}</Button>
        {:else}
            <button class="cd-icon-btn" type="button" aria-label={$t('ui.compose.close')} on:click={() => close()}>
                <Icon name="x" size={16} />
            </button>
        {/if}
    </div>

    {#if step === 'root'}
        <Input bind:value={query} placeholder={$t('ui.compose.searchContacts')} autocomplete="off" />
        <div class="cd-actions">
            <button class="cd-action-row" type="button" on:click={goGroupMembers}>
                <span class="cd-action-icon"><Icon name="users" size={16} /></span>
                {$t('ui.compose.titleGroup')}
            </button>
            <button class="cd-action-row" type="button" on:click={goAddContact}>
                <span class="cd-action-icon"><Icon name="user-plus" size={16} /></span>
                {$t('ui.compose.titleAdd')}
            </button>
        </div>
        <div class="cd-list">
            {#if chat.contacts.length === 0}
                <Muted>{$t('ui.compose.noContacts')}</Muted>
            {:else if filteredContacts.length === 0}
                <Muted>{$t('ui.compose.noMatch')}</Muted>
            {:else}
                {#each filteredContacts as c (c.endpoint_id)}
                    <button class="cd-contact" type="button" on:click={() => openContact(c)}>
                        <PeerSigil id={c.endpoint_id} variant="peer" size={32} />
                        <span class="cd-contact-body">
                            <span class="cd-contact-name">{c.name || shortId(c.endpoint_id)}</span>
                            {#if c.name}<Muted>{shortId(c.endpoint_id)}</Muted>{/if}
                        </span>
                    </button>
                {/each}
            {/if}
        </div>
    {:else if step === 'addContact'}
        <div class="cd-add">
            <!-- Each of the 3 actions (ID/handle/directory) wraps its field+button in its OWN <form> (siblings, not nested) so Enter only triggers its own action; cd-passthrough = display:contents keeps .cd-add layout. -->
            <form class="cd-passthrough" on:submit|preventDefault={submitAddContact}>
                <Input bind:value={view.newId} placeholder="Endpoint ID (64 hex)" autocomplete="off" data-autofocus />
                {#if view.addError}<Muted>{view.addError}</Muted>{/if}
                <Button type="submit" size="sm" variant="primary">{$t('ui.compose.add')}</Button>
            </form>

            {#if view.nearbyLoading}
                <Muted>{$t('ui.compose.scanning')}</Muted>
            {:else if view.nearby.length}
                <Muted>{$t('ui.compose.nearby')}</Muted>
                <List>
                    {#each view.nearby as n (n.endpoint_id)}
                        <Row icon="wifi" title={n.name || shortId(n.endpoint_id)}>
                            <svelte:fragment slot="trailing">
                                <Button size="sm" variant="ghost" on:click={() => view.addFromNearby(n)}>{$t('ui.compose.add')}</Button>
                            </svelte:fragment>
                        </Row>
                    {/each}
                </List>
            {/if}

            <Muted>{$t('ui.compose.qrHint')}</Muted>
            <div class="cd-qr-scan" role="button" tabindex="0" on:paste={onQrPaste}>
                <Icon name="qr-code" size={20} />
                <span>{$t('ui.compose.qrPaste')}</span>
                <Button size="sm" variant="ghost" on:click={() => qrFileInput.click()}>{$t('ui.compose.pickFile')}</Button>
                <input bind:this={qrFileInput} type="file" accept="image/*" on:change={onQrFile} hidden />
            </div>
            {#if qrDecoding}<Muted>{$t('ui.compose.qrReading')}</Muted>{/if}
            {#if qrError}<Muted>{qrError}</Muted>{/if}

            <Muted>{$t('ui.compose.findHandle')}</Muted>
            <form class="cd-presence-search" on:submit|preventDefault={view.searchHandle}>
                <Input bind:value={view.searchQuery} placeholder={$t('ui.compose.handlePlaceholder')} autocomplete="off" />
                <Button type="submit" size="sm" variant="ghost"><Icon name="search" /></Button>
            </form>
            {#if view.searchError}<Muted>{view.searchError}</Muted>{/if}
            {#if view.searchResult}
                <List>
                    <Row icon="wifi" title={view.searchResult.handle || shortId(view.searchResult.endpoint_id)}>
                        <svelte:fragment slot="trailing">
                            <Button size="sm" variant="ghost" on:click={view.addFromSearch}>{$t('ui.compose.add')}</Button>
                        </svelte:fragment>
                    </Row>
                </List>
            {/if}

            <Muted>{$t('ui.compose.findDirectory')}</Muted>
            <!-- Enter submits via the <form>, same mechanism as the two field+button pairs above. -->
            <form class="cd-presence-search" on:submit|preventDefault={view.searchDirectory}>
                <Input bind:value={view.dirQuery} placeholder={$t('ui.compose.dirPlaceholder')} autocomplete="off" />
                <Button type="submit" size="sm" variant="ghost"><Icon name="search" /></Button>
            </form>
            {#if view.dirLoading}
                <Muted>{$t('ui.compose.searching')}</Muted>
            {:else if view.dirSearched && !view.dirResults.length}
                <Muted>{$t('ui.compose.dirNone')}</Muted>
            {:else if view.dirResults.length}
                <List>
                    {#each view.dirResults as d (d.endpoint_id)}
                        <Row icon="globe" title={d.nickname || shortId(d.endpoint_id)}>
                            <svelte:fragment slot="trailing">
                                <Button size="sm" variant="ghost" on:click={() => view.addFromDirectory(d)}>{$t('ui.compose.add')}</Button>
                            </svelte:fragment>
                        </Row>
                    {/each}
                </List>
            {/if}
        </div>
    {:else if step === 'group-members'}
        <Input bind:value={query} placeholder={$t('ui.compose.searchContacts')} autocomplete="off" />
        <div class="cd-list">
            {#each filteredContacts as c (c.endpoint_id)}
                <label class="cd-member-row" class:on={picked.has(c.endpoint_id)}>
                    <input type="checkbox" checked={picked.has(c.endpoint_id)} on:change={() => toggleMember(c.endpoint_id)} />
                    <PeerSigil id={c.endpoint_id} variant="peer" size={32} />
                    <span class="cd-contact-body">
                        <span class="cd-contact-name">{c.name || shortId(c.endpoint_id)}</span>
                        <Muted>{shortId(c.endpoint_id)}</Muted>
                    </span>
                </label>
            {/each}
        </div>
    {:else}
        <form class="cd-group-name" on:submit|preventDefault={submitGroup}>
            <Input bind:value={groupTitle} placeholder={$t('ui.compose.groupName')} autocomplete="off" data-autofocus />
            <Button type="submit" variant="primary" disabled={!groupTitle.trim()}>{$t('ui.compose.createGroup')}</Button>
        </form>
    {/if}
</div>

<style>
    @layer dlabsos.components {
        .cd-frame {
            width: 22rem; max-height: 32rem; display: flex; flex-direction: column;
            gap: var(--dlabsos-space-2); padding: var(--dlabsos-space-4);
            background: var(--dlabsos-panel-bg); border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-lg); box-shadow: var(--dlabsos-shadow-lg); overflow: hidden;
        }
        .cd-header { display: flex; align-items: center; gap: var(--dlabsos-space-2); }
        .cd-title { flex: 1; font-weight: 700; font-size: 1rem; }
        .cd-icon-btn {
            border: none; background: transparent; color: var(--dlabsos-text-muted); cursor: pointer;
            display: grid; place-items: center; padding: 0.25rem; border-radius: var(--dlabsos-radius-full);
        }
        .cd-icon-btn:hover { background: var(--dlabsos-surface-soft); color: var(--dlabsos-text); }
        .cd-actions { display: flex; flex-direction: column; gap: 2px; }
        .cd-action-row, .cd-contact, .cd-member-row {
            display: flex; align-items: center; gap: var(--dlabsos-space-2); width: 100%;
            padding: var(--dlabsos-space-2); border: none; background: transparent;
            border-radius: var(--dlabsos-radius-md); cursor: pointer; text-align: left; color: inherit;
        }
        .cd-action-row:hover, .cd-contact:hover, .cd-member-row:hover { background: var(--dlabsos-surface-soft); }
        .cd-action-icon {
            width: 32px; height: 32px; flex-shrink: 0; display: grid; place-items: center;
            border-radius: var(--dlabsos-radius-full); background: rgb(var(--dlabsos-blue-rgb) / 0.18); color: var(--dlabsos-blue);
        }
        .cd-list { display: flex; flex-direction: column; gap: 2px; overflow-y: auto; min-height: 0; }
        .cd-contact-body { display: flex; flex-direction: column; gap: 0; min-width: 0; }
        .cd-contact-name { font-weight: 600; }
        .cd-member-row.on { background: rgb(var(--dlabsos-blue-rgb) / 0.1); }
        .cd-add { display: flex; flex-direction: column; align-items: stretch; gap: var(--dlabsos-space-2); overflow-y: auto; }
        /* display:contents makes the <form> boxless so its children stay direct flex items of .cd-add. */
        .cd-passthrough { display: contents; }
        .cd-presence-search { margin: 0; display: flex; gap: var(--dlabsos-space-2); align-items: stretch; }
        .cd-presence-search :global(input) { flex: 1; }
        .cd-qr-scan {
            display: flex; flex-direction: column; align-items: center; gap: var(--dlabsos-space-2);
            padding: var(--dlabsos-space-4); border: 1px dashed var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-md); color: var(--dlabsos-text-muted); text-align: center; cursor: text;
        }
        .cd-group-name { margin: 0; display: flex; flex-direction: column; gap: var(--dlabsos-space-3); }
    }
</style>
