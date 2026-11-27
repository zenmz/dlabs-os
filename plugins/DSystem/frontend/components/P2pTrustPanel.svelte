<script>
    import { onMount, onDestroy } from 'svelte';
    import { scopedT } from '@dlabsos/i18n';
    import {
        Alert,
        Badge,
        Button,
        Card,
        CodeBlock,
        EmptyState,
        Input,
        Muted,
        Row,
        SectionTitle,
        SegmentedControl,
        SettingsList,
        StatTile,
        Textarea,
    } from '@dlabsos/ui';
    import Copy from '@lucide/svelte/icons/copy';
    import RefreshCw from '@lucide/svelte/icons/refresh-cw';
    import ShieldCheck from '@lucide/svelte/icons/shield-check';
    import Trash2 from '@lucide/svelte/icons/trash-2';
    import { caState } from '../stores/caStore.js';
    import { pairingState } from '../stores/pairingStore.js';

    const t = scopedT('dsystem');

    let activeTab = 'status';
    let pairingSubMode = 'host';
    let newCaPubkey = '';
    let memberEndpointId = '';
    let issuedCertJson = '';
    let importCertJson = '';
    let inputPairingPin = '';
    let inputDeviceName = '';
    let copyNotice = '';
    let formError = '';
    let formSuccess = '';
    let compacting = false;

    $: tabOptions = [
        { value: 'status', label: $t('p2p.tab.status') },
        { value: 'pairing', label: $t('p2p.tab.pairing') },
        { value: 'issue', label: $t('p2p.tab.issue') },
        { value: 'trusted', label: $t('p2p.tab.trusted') },
        { value: 'mailbox', label: $t('p2p.tab.mailbox') },
    ];

    $: pairingModeOptions = [
        { value: 'host', label: $t('p2p.sub.host') },
        { value: 'join', label: $t('p2p.sub.join') },
        { value: 'lan', label: $t('p2p.sub.lan', { count: $pairingState.lanNeighbors.length }) },
    ];

    onMount(() => {
        caState.loadStatus().catch(() => {});
        caState.loadDiagnostics().catch(() => {});
    });

    onDestroy(() => {
        pairingState.stopPolling();
    });

    function errorText(e, fallbackKey) {
        if (e.key) {
            const key = e.key.replace(/^p2pCa\./, 'p2p.');
            return $t(key, { status: e.status });
        }
        return e.message || $t(fallbackKey);
    }

    function resetNotices() {
        formError = '';
        formSuccess = '';
        copyNotice = '';
        pairingState.resetError();
    }

    function handleTabChange(e) {
        activeTab = e.detail;
        resetNotices();
        if (activeTab === 'pairing') {
            if (!$pairingState.activeSession) {
                pairingState.createSession().catch(() => {});
            }
            pairingState.fetchLanNeighbors().catch(() => {});
        } else if (activeTab === 'mailbox') {
            caState.loadDiagnostics().catch(() => {});
        }
    }

    async function handleCreatePairingSession() {
        resetNotices();
        try {
            await pairingState.createSession();
            formSuccess = $t('p2p.msg.sessionCreated');
        } catch (e) {
            formError = errorText(e, 'p2p.error.createSession');
        }
    }

    async function handleJoinPairing() {
        resetNotices();
        const pinOrToken = inputPairingPin.trim();
        if (!pinOrToken) {
            formError = $t('p2p.msg.pinRequired');
            return;
        }
        const endpointId = $caState.status?.member_endpoint_id || '';
        if (!endpointId) {
            formError = $t('p2p.msg.endpointNotReadyWait');
            return;
        }
        try {
            await pairingState.joinSession(pinOrToken, {
                endpoint_id: endpointId,
                name: inputDeviceName.trim() || $t('p2p.msg.defaultDeviceName'),
                ca_pubkey: $caState.status?.ca_pubkey || null,
            });
            formSuccess = $t('p2p.msg.joinSent');
            inputPairingPin = '';
        } catch (e) {
            formError = errorText(e, 'p2p.error.join');
        }
    }

    async function handleConfirmPairing(approve) {
        resetNotices();
        const session = $pairingState.activeSession;
        if (!session?.token) return;
        try {
            await pairingState.confirmSession(session.token, approve);
            if (approve) {
                formSuccess = $t('p2p.msg.approved');
                caState.loadStatus().catch(() => {});
            } else {
                formSuccess = $t('p2p.msg.rejected');
            }
        } catch (e) {
            formError = errorText(e, 'p2p.error.confirm');
        }
    }

    async function handleQuickPairLan(neighbor) {
        resetNotices();
        if (neighbor.is_trusted) {
            formSuccess = $t('p2p.msg.alreadyTrusted');
            return;
        }
        const endpointId = $caState.status?.member_endpoint_id || '';
        if (!endpointId) {
            formError = $t('p2p.msg.endpointNotReady');
            return;
        }
        try {
            formSuccess = $t('p2p.msg.startingPairing', { name: neighbor.name || neighbor.endpoint_id.slice(0, 12) });
            await pairingState.createSession($t('p2p.msg.lanLabel', { name: neighbor.name || $t('p2p.msg.neighborFallback') }));
            pairingSubMode = 'host';
        } catch (e) {
            formError = errorText(e, 'p2p.error.lan');
        }
    }

    async function handleAddTrustedCa() {
        resetNotices();
        const key = newCaPubkey.trim();
        if (!key || key.length !== 64 || !/^[0-9a-f]{64}$/i.test(key)) {
            formError = $t('p2p.msg.caKeyFormat');
            return;
        }
        try {
            await caState.addTrustedCa(key);
            newCaPubkey = '';
            formSuccess = $t('p2p.msg.caAdded');
        } catch (e) {
            formError = errorText(e, 'p2p.error.addCa');
        }
    }

    async function handleRemoveTrustedCa(key) {
        resetNotices();
        try {
            await caState.removeTrustedCa(key);
            formSuccess = $t('p2p.msg.caRemoved');
        } catch (e) {
            formError = errorText(e, 'p2p.error.removeCa');
        }
    }

    async function handleIssueCert() {
        resetNotices();
        const id = memberEndpointId.trim();
        if (!id || id.length !== 64 || !/^[0-9a-f]{64}$/i.test(id)) {
            formError = $t('p2p.msg.memberIdFormat');
            return;
        }
        try {
            const cert = await caState.issueCert(id);
            issuedCertJson = JSON.stringify(cert, null, 2);
            formSuccess = $t('p2p.msg.certIssued');
        } catch (e) {
            formError = errorText(e, 'p2p.error.issue');
        }
    }

    async function handleImportCert() {
        resetNotices();
        if (!importCertJson.trim()) {
            formError = $t('p2p.msg.certEmpty');
            return;
        }
        try {
            const cert = JSON.parse(importCertJson.trim());
            if (!cert.payload || !cert.signature || !cert.ca_pubkey) {
                formError = $t('p2p.msg.certInvalid');
                return;
            }
            await caState.importCert(cert);
            importCertJson = '';
            formSuccess = $t('p2p.msg.certImported');
        } catch (e) {
            formError = errorText(e, 'p2p.error.import');
        }
    }

    async function copyToClipboard(text) {
        try {
            await navigator.clipboard.writeText(text);
            copyNotice = $t('p2p.msg.copied');
            setTimeout(() => { copyNotice = ''; }, 2500);
        } catch {
            copyNotice = $t('p2p.msg.copyFailed');
        }
    }

    async function handleCompactMailbox() {
        resetNotices();
        compacting = true;
        try {
            const res = await caState.compactMailbox({ dry_run: false });
            formSuccess = $t('p2p.msg.compacted', { files: res.files_removed, size: res.bytes_freed_formatted });
        } catch (e) {
            formError = errorText(e, 'p2p.error.compact');
        } finally {
            compacting = false;
        }
    }

    function diagTone(health) {
        if (health === 'critical') return 'danger';
        if (health === 'warning') return 'warn';
        return 'success';
    }
</script>

<div class="dsys-panel-stack">
    <SegmentedControl options={tabOptions} bind:value={activeTab} size="sm" on:change={handleTabChange} />

    {#if formError}
        <Alert variant="danger">{formError}</Alert>
    {/if}
    {#if formSuccess}
        <Alert variant="success">{formSuccess}</Alert>
    {/if}
    {#if copyNotice}
        <Alert variant="info">{copyNotice}</Alert>
    {/if}

    {#if activeTab === 'status'}
        <SettingsList>
            <Row
                title={$t('p2p.role.label')}
                description={$caState.status.is_founder ? $t('p2p.role.founderHint') : $t('p2p.role.memberHint')}
            >
                <Badge slot="trailing" variant={$caState.status.is_founder ? 'accent' : 'default'}>
                    {$caState.status.is_founder ? $t('p2p.role.founder') : $t('p2p.role.member')}
                </Badge>
            </Row>
            <Row title={$t('p2p.membership.label')}>
                <Badge slot="trailing" variant={$caState.status.has_member_cert ? 'success' : 'warning'}>
                    {$caState.status.has_member_cert ? $t('p2p.membership.active') : $t('p2p.membership.none')}
                </Badge>
            </Row>
            {#if $caState.status.member_endpoint_id}
                <Row title={$t('p2p.endpointId')} description={$caState.status.member_endpoint_id}>
                    <Button slot="trailing" size="sm" on:click={() => copyToClipboard($caState.status.member_endpoint_id)}>
                        <Copy size={13} strokeWidth={2} /> {$t('p2p.copy')}
                    </Button>
                </Row>
            {/if}
        </SettingsList>

        <SectionTitle text={$t('p2p.import.title')} />
        <Muted>{$t('p2p.import.hint')}</Muted>
        <Textarea rows={4} bind:value={importCertJson} placeholder={$t('p2p.import.placeholder')} />
        <div class="dsys-inline-end">
            <Button variant="primary" size="sm" on:click={handleImportCert}>
                <ShieldCheck size={14} strokeWidth={2} /> {$t('p2p.import.button')}
            </Button>
        </div>

    {:else if activeTab === 'pairing'}
        <SegmentedControl options={pairingModeOptions} bind:value={pairingSubMode} size="sm" />

        {#if pairingSubMode === 'host'}
            {@const sess = $pairingState.activeSession}
            {#if sess?.status === 'pending_confirm' && sess.client}
                <Card>
                    <div class="dsys-panel-stack">
                        <Badge variant="accent">{$t('p2p.consent.badge')}</Badge>
                        <strong>{$t('p2p.consent.title')}</strong>
                        <Muted>
                            {$t('p2p.consent.device')} <strong>{sess.client.name}</strong> ({sess.client.endpoint_id?.slice(0, 12)}…) {$t('p2p.consent.wants')}
                        </Muted>
                        <div class="dsys-row-actions">
                            <Button variant="primary" size="sm" on:click={() => handleConfirmPairing(true)}>{$t('p2p.consent.allow')}</Button>
                            <Button variant="danger" size="sm" on:click={() => handleConfirmPairing(false)}>{$t('p2p.consent.reject')}</Button>
                        </div>
                    </div>
                </Card>
            {:else if sess?.status === 'approved'}
                <Alert variant="success" title={$t('p2p.done.title')}>
                    {$t('p2p.done.before')} <strong>{$t('p2p.done.peer')}</strong>.
                </Alert>
                <Button size="sm" on:click={handleCreatePairingSession}>{$t('p2p.done.newSession')}</Button>
            {:else if sess}
                <Card>
                    <div class="dsys-pairing-host">
                        {#if sess.qr_image_url}
                            <img class="dsys-qr-img" src={sess.qr_image_url} alt={$t('p2p.qr.alt')} />
                        {:else}
                            <Muted>{$t('p2p.qr.loading')}</Muted>
                        {/if}
                        <div class="dsys-panel-stack">
                            <Muted>{$t('p2p.pin.label')}</Muted>
                            <div class="dsys-pin-row">
                                <code class="dsys-pin-code">{sess.pin}</code>
                                <Button size="sm" on:click={() => copyToClipboard(sess.pin)}>
                                    <Copy size={13} strokeWidth={2} /> {$t('p2p.copy')}
                                </Button>
                                <Button size="sm" on:click={handleCreatePairingSession}>
                                    <RefreshCw size={13} strokeWidth={2} /> {$t('p2p.pin.refresh')}
                                </Button>
                            </div>
                        </div>
                    </div>
                </Card>
            {:else}
                <EmptyState compact>
                    {$t('p2p.empty.noSession')}
                </EmptyState>
                <div class="dsys-inline-end">
                    <Button variant="primary" size="sm" on:click={handleCreatePairingSession}>{$t('p2p.empty.create')}</Button>
                </div>
            {/if}

        {:else if pairingSubMode === 'join'}
            <div class="dsys-panel-stack">
                <SectionTitle text={$t('p2p.join.pinLabel')} />
                <Input bind:value={inputPairingPin} placeholder={$t('p2p.join.pinPlaceholder')} />
                <Muted>{$t('p2p.join.pinHint')}</Muted>
                <SectionTitle text={$t('p2p.join.nameLabel')} />
                <Input bind:value={inputDeviceName} placeholder={$t('p2p.join.namePlaceholder')} />
                <div class="dsys-inline-end">
                    <Button variant="primary" size="sm" disabled={$pairingState.loading} on:click={handleJoinPairing}>
                        {$pairingState.loading ? $t('p2p.join.connecting') : $t('p2p.join.request')}
                    </Button>
                </div>
            </div>

        {:else if pairingSubMode === 'lan'}
            <div class="dsys-log-bar">
                <Muted>{$t('p2p.lan.desc')}</Muted>
                <Button size="sm" disabled={$pairingState.lanLoading} on:click={() => pairingState.fetchLanNeighbors()}>
                    <RefreshCw size={13} strokeWidth={2} /> {$pairingState.lanLoading ? $t('p2p.lan.scanning') : $t('p2p.lan.rescan')}
                </Button>
            </div>
            {#if $pairingState.lanNeighbors.length === 0}
                <EmptyState compact>{$t('p2p.lan.none')}</EmptyState>
            {:else}
                <SettingsList>
                    {#each $pairingState.lanNeighbors as neighbor (neighbor.endpoint_id)}
                        <Row title={neighbor.name || $t('p2p.lan.unnamed')} description={neighbor.endpoint_id}>
                            <svelte:fragment slot="badges">
                                {#if neighbor.is_trusted}
                                    <Badge variant="success">{$t('p2p.lan.trusted')}</Badge>
                                {:else}
                                    <Badge>{$t('p2p.lan.neighbor')}</Badge>
                                {/if}
                            </svelte:fragment>
                            <Button
                                slot="trailing"
                                size="sm"
                                variant={neighbor.is_trusted ? 'default' : 'primary'}
                                disabled={neighbor.is_trusted}
                                on:click={() => handleQuickPairLan(neighbor)}
                            >
                                {neighbor.is_trusted ? $t('p2p.lan.alreadyTrusted') : $t('p2p.lan.quickPair')}
                            </Button>
                        </Row>
                    {/each}
                </SettingsList>
            {/if}
        {/if}

    {:else if activeTab === 'issue'}
        <SectionTitle text={$t('p2p.issue.title')} />
        <Muted>{$t('p2p.issue.desc')}</Muted>
        {#if $caState.status.ca_pubkey}
            <SettingsList>
                <Row title={$t('p2p.issue.ownKey')} description={$caState.status.ca_pubkey}>
                    <Button slot="trailing" size="sm" on:click={() => copyToClipboard($caState.status.ca_pubkey)}>
                        <Copy size={13} strokeWidth={2} /> {$t('p2p.copy')}
                    </Button>
                </Row>
            </SettingsList>
        {/if}
        <SectionTitle text={$t('p2p.issue.memberLabel')} />
        <div class="dsys-input-row">
            <Input bind:value={memberEndpointId} placeholder={$t('p2p.issue.memberPlaceholder')} />
            <Button variant="primary" size="sm" on:click={handleIssueCert}>{$t('p2p.issue.button')}</Button>
        </div>
        {#if issuedCertJson}
            <SectionTitle text={$t('p2p.issue.result')} />
            <CodeBlock code={issuedCertJson} language="json" maxHeight="14rem" />
            <div class="dsys-inline-end">
                <Button size="sm" on:click={() => copyToClipboard(issuedCertJson)}>
                    <Copy size={13} strokeWidth={2} /> {$t('p2p.issue.copyJson')}
                </Button>
            </div>
        {/if}

    {:else if activeTab === 'trusted'}
        <SectionTitle text={$t('p2p.trusted.title')} />
        <Muted>{$t('p2p.trusted.desc')}</Muted>
        <div class="dsys-input-row">
            <Input bind:value={newCaPubkey} placeholder={$t('p2p.trusted.placeholder')} />
            <Button variant="primary" size="sm" on:click={handleAddTrustedCa}>{$t('p2p.trusted.add')}</Button>
        </div>
        {#if ($caState.status.trusted_ca_pubkeys || []).length === 0}
            <EmptyState compact>{$t('p2p.trusted.empty')}</EmptyState>
        {:else}
            <SettingsList>
                {#each $caState.status.trusted_ca_pubkeys as key (key)}
                    <Row title={key}>
                        <Button
                            slot="trailing"
                            size="sm"
                            variant="danger"
                            title={$t('p2p.trusted.revokeTitle')}
                            on:click={() => handleRemoveTrustedCa(key)}
                        >
                            <Trash2 size={13} strokeWidth={2} /> {$t('p2p.trusted.revoke')}
                        </Button>
                    </Row>
                {/each}
            </SettingsList>
        {/if}

    {:else if activeTab === 'mailbox'}
        {@const diag = $caState.diagnostics}
        <SectionTitle text={$t('p2p.mailbox.title')} />
        <Muted>{$t('p2p.mailbox.desc')}</Muted>
        {#if diag}
            <div class="dsys-stat-grid">
                <StatTile label={$t('p2p.mailbox.outbox')} value={diag.outbox_count ?? 0} caption={$t('p2p.mailbox.pending')} />
                <StatTile label={$t('p2p.mailbox.inbox')} value={diag.inbox_pending ?? 0} caption={$t('p2p.mailbox.queued')} />
                <StatTile label={$t('p2p.mailbox.disk')} value={diag.disk_usage_formatted ?? '0 B'} />
                <StatTile label={$t('p2p.mailbox.health')} value={diag.health ?? 'healthy'} tone={diagTone(diag.health)} />
            </div>
            <SettingsList>
                <Row title={$t('p2p.compact.title')} description={$t('p2p.compact.desc')}>
                    <Button slot="trailing" size="sm" variant="primary" disabled={compacting} on:click={handleCompactMailbox}>
                        {compacting ? $t('p2p.compact.processing') : $t('p2p.compact.button')}
                    </Button>
                </Row>
            </SettingsList>
        {:else}
            <EmptyState compact>{$t('p2p.mailbox.loading')}</EmptyState>
        {/if}
    {/if}
</div>

<style>
    .dsys-panel-stack {
        display: flex;
        flex-direction: column;
        gap: 0.75rem;
    }
    .dsys-stat-grid {
        display: grid;
        grid-template-columns: repeat(4, minmax(0, 1fr));
        gap: 0.55rem;
    }
    .dsys-input-row {
        display: grid;
        grid-template-columns: 1fr auto;
        gap: 0.5rem;
        align-items: center;
    }
    .dsys-inline-end {
        display: flex;
        justify-content: flex-end;
    }
    .dsys-row-actions {
        display: flex;
        align-items: center;
        gap: 0.4rem;
    }
    .dsys-log-bar {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 0.5rem;
    }
    .dsys-pairing-host {
        display: flex;
        align-items: center;
        gap: 1rem;
        flex-wrap: wrap;
    }
    .dsys-qr-img {
        width: 140px;
        height: 140px;
        border-radius: var(--dlabsos-radius-md);
        border: 1px solid var(--dlabsos-panel-border);
        background: #ffffff;
    }
    .dsys-pin-row {
        display: flex;
        align-items: center;
        gap: 0.5rem;
        flex-wrap: wrap;
    }
    .dsys-pin-code {
        font-size: 1.25rem;
        font-weight: 700;
        letter-spacing: 0.18em;
        padding: 0.25rem 0.6rem;
        border-radius: var(--dlabsos-radius-md);
        background: var(--dlabsos-panel-bg-muted);
        border: 1px solid var(--dlabsos-panel-border);
    }
</style>
