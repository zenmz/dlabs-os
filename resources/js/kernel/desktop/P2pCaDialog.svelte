<script>
    import { onMount, onDestroy } from 'svelte';
    import { Modal, Button, Badge } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';
    import { caState } from '../p2p/caStore.js';
    import { pairingState } from '../p2p/pairingStore.js';

    export let onClose = () => {};

    let activeTab = 'status'; // 'status' | 'pairing' | 'issue' | 'trusted' | 'mailbox'
    let newCaPubkey = '';
    let memberEndpointId = '';
    let issuedCertJson = '';
    let importCertJson = '';
    let copyNotice = '';
    let formError = '';
    let formSuccess = '';
    let compacting = false;

    // Live Pairing state
    let pairingSubMode = 'host'; // 'host' | 'join' | 'lan'
    let inputPairingPin = '';
    let inputDeviceName = '';

    onMount(() => {
        caState.loadStatus().catch(() => {});
        caState.loadDiagnostics().catch(() => {});
    });

    onDestroy(() => {
        pairingState.stopPolling();
    });

    function errorText(e, fallbackKey) {
        if (e.key) return $t(e.key, { status: e.status });
        return e.message || $t(fallbackKey);
    }

    function resetNotices() {
        formError = '';
        formSuccess = '';
        copyNotice = '';
        pairingState.resetError();
    }

    async function handleCreatePairingSession() {
        resetNotices();
        try {
            await pairingState.createSession();
            formSuccess = $t('p2pCa.msg.sessionCreated');
        } catch (e) {
            formError = errorText(e, 'p2pCa.error.createSession');
        }
    }

    async function handleJoinPairing() {
        resetNotices();
        const pinOrToken = inputPairingPin.trim();
        if (!pinOrToken) {
            formError = $t('p2pCa.msg.pinRequired');
            return;
        }

        const endpointId = $caState.status?.member_endpoint_id || '';
        if (!endpointId) {
            formError = $t('p2pCa.msg.endpointNotReadyWait');
            return;
        }

        try {
            await pairingState.joinSession(pinOrToken, {
                endpoint_id: endpointId,
                name: inputDeviceName.trim() || $t('p2pCa.msg.defaultDeviceName'),
                ca_pubkey: $caState.status?.ca_pubkey || null,
            });
            formSuccess = $t('p2pCa.msg.joinSent');
            inputPairingPin = '';
        } catch (e) {
            formError = errorText(e, 'p2pCa.error.join');
        }
    }

    async function handleConfirmPairing(approve) {
        resetNotices();
        const session = $pairingState.activeSession;
        if (!session?.token) return;

        try {
            await pairingState.confirmSession(session.token, approve);
            if (approve) {
                formSuccess = $t('p2pCa.msg.approved');
                caState.loadStatus().catch(() => {});
            } else {
                formSuccess = $t('p2pCa.msg.rejected');
            }
        } catch (e) {
            formError = errorText(e, 'p2pCa.error.confirm');
        }
    }

    async function handleCancelPairing() {
        resetNotices();
        const session = $pairingState.activeSession;
        if (session?.token) {
            await pairingState.cancelSession(session.token);
            formSuccess = $t('p2pCa.msg.cancelled');
        }
    }

    async function handleQuickPairLan(neighbor) {
        resetNotices();
        if (neighbor.is_trusted) {
            formSuccess = $t('p2pCa.msg.alreadyTrusted');
            return;
        }

        const endpointId = $caState.status?.member_endpoint_id || '';
        if (!endpointId) {
            formError = $t('p2pCa.msg.endpointNotReady');
            return;
        }

        try {
            formSuccess = $t('p2pCa.msg.startingPairing', { name: neighbor.name || neighbor.endpoint_id.slice(0, 12) });
            // Host creates session and auto-shares
            const session = await pairingState.createSession($t('p2pCa.msg.lanLabel', { name: neighbor.name || $t('p2pCa.msg.neighborFallback') }));
            pairingSubMode = 'host';
        } catch (e) {
            formError = errorText(e, 'p2pCa.error.lan');
        }
    }

    async function handleAddTrustedCa() {
        resetNotices();
        const key = newCaPubkey.trim();
        if (!key || key.length !== 64 || !/^[0-9a-f]{64}$/i.test(key)) {
            formError = $t('p2pCa.msg.caKeyFormat');
            return;
        }
        try {
            await caState.addTrustedCa(key);
            newCaPubkey = '';
            formSuccess = $t('p2pCa.msg.caAdded');
        } catch (e) {
            formError = errorText(e, 'p2pCa.error.addCa');
        }
    }

    async function handleRemoveTrustedCa(key) {
        resetNotices();
        try {
            await caState.removeTrustedCa(key);
            formSuccess = $t('p2pCa.msg.caRemoved');
        } catch (e) {
            formError = errorText(e, 'p2pCa.error.removeCa');
        }
    }

    async function handleIssueCert() {
        resetNotices();
        const id = memberEndpointId.trim();
        if (!id || id.length !== 64 || !/^[0-9a-f]{64}$/i.test(id)) {
            formError = $t('p2pCa.msg.memberIdFormat');
            return;
        }
        try {
            const cert = await caState.issueCert(id);
            issuedCertJson = JSON.stringify(cert, null, 2);
            formSuccess = $t('p2pCa.msg.certIssued');
        } catch (e) {
            formError = errorText(e, 'p2pCa.error.issue');
        }
    }

    async function handleImportCert() {
        resetNotices();
        if (!importCertJson.trim()) {
            formError = $t('p2pCa.msg.certEmpty');
            return;
        }
        try {
            const cert = JSON.parse(importCertJson.trim());
            if (!cert.payload || !cert.signature || !cert.ca_pubkey) {
                formError = $t('p2pCa.msg.certInvalid');
                return;
            }
            await caState.importCert(cert);
            importCertJson = '';
            formSuccess = $t('p2pCa.msg.certImported');
        } catch (e) {
            formError = errorText(e, 'p2pCa.error.import');
        }
    }

    async function copyToClipboard(text) {
        try {
            await navigator.clipboard.writeText(text);
            copyNotice = $t('p2pCa.msg.copied');
            setTimeout(() => { copyNotice = ''; }, 2500);
        } catch {
            copyNotice = $t('p2pCa.msg.copyFailed');
        }
    }

    async function handleCompactMailbox() {
        resetNotices();
        compacting = true;
        try {
            const res = await caState.compactMailbox({ dry_run: false });
            formSuccess = $t('p2pCa.msg.compacted', { files: res.files_removed, size: res.bytes_freed_formatted });
        } catch (e) {
            formError = errorText(e, 'p2pCa.error.compact');
        } finally {
            compacting = false;
        }
    }
</script>

<Modal bare shadow={false} draggable={false} label={$t('p2pCa.title')} on:backdrop={onClose}>
    <div class="ca-dialog">
        <header class="ca-dialog-header">
            <div class="header-left">
                <h2>{$t('p2pCa.title')}</h2>
                <span class="header-desc">{$t('p2pCa.subtitle')}</span>
            </div>
            <button type="button" class="close-btn" aria-label={$t('dialog.close')} on:click={onClose}>✕</button>
        </header>

        <div class="ca-nav-tabs">
            <button
                type="button"
                class="tab-btn"
                class:is-active={activeTab === 'status'}
                on:click={() => { activeTab = 'status'; resetNotices(); }}
            >
                {$t('p2pCa.tab.status')}
            </button>
            <button
                type="button"
                class="tab-btn"
                class:is-active={activeTab === 'pairing'}
                on:click={() => {
                    activeTab = 'pairing';
                    resetNotices();
                    if (!$pairingState.activeSession) {
                        pairingState.createSession().catch(() => {});
                    }
                    pairingState.fetchLanNeighbors().catch(() => {});
                }}
            >
                {$t('p2pCa.tab.pairing')}
            </button>
            <button
                type="button"
                class="tab-btn"
                class:is-active={activeTab === 'issue'}
                on:click={() => { activeTab = 'issue'; resetNotices(); }}
            >
                {$t('p2pCa.tab.issue')}
            </button>
            <button
                type="button"
                class="tab-btn"
                class:is-active={activeTab === 'trusted'}
                on:click={() => { activeTab = 'trusted'; resetNotices(); }}
            >
                {$t('p2pCa.tab.trusted')}
            </button>
            <button
                type="button"
                class="tab-btn"
                class:is-active={activeTab === 'mailbox'}
                on:click={() => { activeTab = 'mailbox'; resetNotices(); caState.loadDiagnostics().catch(() => {}); }}
            >
                {$t('p2pCa.tab.mailbox')}
            </button>
        </div>

        {#if formError}
            <div class="alert-box alert-error">{formError}</div>
        {/if}
        {#if formSuccess}
            <div class="alert-box alert-success">{formSuccess}</div>
        {/if}

        <div class="ca-dialog-body">
            {#if activeTab === 'status'}
                <div class="tab-pane">
                    <div class="status-cards">
                        <div class="status-card">
                            <span class="card-label">{$t('p2pCa.role.label')}</span>
                            <div class="card-value">
                                {#if $caState.status.is_founder}
                                    <Badge size="sm" variant="primary">{$t('p2pCa.role.founder')}</Badge>
                                {:else}
                                    <Badge size="sm" variant="neutral">{$t('p2pCa.role.member')}</Badge>
                                {/if}
                            </div>
                            <p class="card-hint">
                                {$caState.status.is_founder
                                    ? $t('p2pCa.role.founderHint')
                                    : $t('p2pCa.role.memberHint')}
                            </p>
                        </div>

                        <div class="status-card">
                            <span class="card-label">{$t('p2pCa.membership.label')}</span>
                            <div class="card-value">
                                {#if $caState.status.has_member_cert}
                                    <Badge size="sm" variant="success">{$t('p2pCa.membership.active')}</Badge>
                                {:else}
                                    <Badge size="sm" variant="warning">{$t('p2pCa.membership.none')}</Badge>
                                {/if}
                            </div>
                            {#if $caState.status.has_member_cert && $caState.status.member_endpoint_id}
                                <div class="hex-snippet" title={$caState.status.member_endpoint_id}>
                                    ID: {$caState.status.member_endpoint_id}
                                </div>
                            {/if}
                        </div>
                    </div>

                    <div class="import-section">
                        <h3>{$t('p2pCa.import.title')}</h3>
                        <p class="section-hint">
                            {$t('p2pCa.import.hint')}
                        </p>
                        <textarea
                            bind:value={importCertJson}
                            class="code-textarea"
                            rows="4"
                            placeholder={$t('p2pCa.import.placeholder')}
                        ></textarea>
                        <div class="action-row">
                            <Button size="sm" variant="primary" on:click={handleImportCert}>
                                {$t('p2pCa.import.button')}
                            </Button>
                        </div>
                    </div>
                </div>
            {:else if activeTab === 'pairing'}
                <div class="tab-pane">
                    <div class="pairing-mode-tabs">
                        <button
                            type="button"
                            class="subtab-btn"
                            class:is-active={pairingSubMode === 'host'}
                            on:click={() => { pairingSubMode = 'host'; resetNotices(); }}
                        >
                            {$t('p2pCa.sub.host')}
                        </button>
                        <button
                            type="button"
                            class="subtab-btn"
                            class:is-active={pairingSubMode === 'join'}
                            on:click={() => { pairingSubMode = 'join'; resetNotices(); }}
                        >
                            {$t('p2pCa.sub.join')}
                        </button>
                        <button
                            type="button"
                            class="subtab-btn"
                            class:is-active={pairingSubMode === 'lan'}
                            on:click={() => {
                                pairingSubMode = 'lan';
                                resetNotices();
                                pairingState.fetchLanNeighbors().catch(() => {});
                            }}
                        >
                            {$t('p2pCa.sub.lan', { count: $pairingState.lanNeighbors.length })}
                        </button>
                    </div>

                    {#if pairingSubMode === 'host'}
                        {#if $pairingState.activeSession}
                            {#if $pairingState.activeSession.status === 'requested' && $pairingState.activeSession.client}
                                <div class="pairing-consent-box">
                                    <div class="consent-header">
                                        <Badge size="sm" variant="warning">{$t('p2pCa.consent.badge')}</Badge>
                                        <h4>{$t('p2pCa.consent.title')}</h4>
                                    </div>
                                    <p class="consent-msg">
                                        {$t('p2pCa.consent.device')} <strong>{$pairingState.activeSession.client.name}</strong> 
                                        (<span class="monospace">{$pairingState.activeSession.client.endpoint_id.slice(0, 16)}...</span>)
                                        {$t('p2pCa.consent.wants')}
                                    </p>
                                    <div class="consent-actions">
                                        <Button size="sm" variant="success" on:click={() => handleConfirmPairing(true)}>
                                            {$t('p2pCa.consent.allow')}
                                        </Button>
                                        <Button size="sm" variant="secondary" on:click={() => handleConfirmPairing(false)}>
                                            {$t('p2pCa.consent.reject')}
                                        </Button>
                                    </div>
                                </div>
                            {:else if $pairingState.activeSession.status === 'approved'}
                                <div class="pairing-success-box">
                                    <Badge size="sm" variant="success">{$t('p2pCa.done.badge')}</Badge>
                                    <h4>{$t('p2pCa.done.title')}</h4>
                                    <p>{$t('p2pCa.done.before')} <strong>{$t('p2pCa.done.peer')}</strong>.</p>
                                    <Button size="sm" variant="primary" on:click={handleCreatePairingSession}>
                                        {$t('p2pCa.done.newSession')}
                                    </Button>
                                </div>
                            {:else}
                                <div class="pairing-host-card">
                                    <div class="pairing-qr-wrapper">
                                        {#if $pairingState.activeSession.qr_image_url}
                                            <img
                                                src={$pairingState.activeSession.qr_image_url}
                                                alt={$t('p2pCa.qr.alt')}
                                                class="qr-code-img"
                                            />
                                        {:else}
                                            <div class="qr-placeholder">{$t('p2pCa.qr.loading')}</div>
                                        {/if}
                                    </div>
                                    <div class="pairing-details">
                                        <span class="pairing-label">{$t('p2pCa.pin.label')}</span>
                                        <div class="pin-display">
                                            <span class="pin-digits">{$pairingState.activeSession.pin}</span>
                                            <button
                                                type="button"
                                                class="copy-pin-btn"
                                                title={$t('p2pCa.pin.copyTitle')}
                                                on:click={() => copyToClipboard($pairingState.activeSession.pin)}
                                            >
                                                {$t('p2pCa.copy')}
                                            </button>
                                        </div>
                                        <p class="pairing-hint">
                                            {$t('p2pCa.pin.hintBefore')} <em>{$t('p2pCa.sub.join')}</em> {$t('p2pCa.pin.hintAfter')}
                                        </p>
                                        <div class="host-actions">
                                            <Button size="sm" variant="secondary" on:click={handleCreatePairingSession}>
                                                {$t('p2pCa.pin.refresh')}
                                            </Button>
                                            <Button size="sm" variant="secondary" on:click={handleCancelPairing}>
                                                {$t('dialog.cancel')}
                                            </Button>
                                        </div>
                                    </div>
                                </div>
                            {/if}
                        {:else}
                            <div class="empty-state">
                                <p>{$t('p2pCa.empty.noSession')}</p>
                                <Button size="sm" variant="primary" on:click={handleCreatePairingSession}>
                                    {$t('p2pCa.empty.create')}
                                </Button>
                            </div>
                        {/if}
                    {:else if pairingSubMode === 'join'}
                        <div class="join-pane">
                            <div class="form-group">
                                <label for="pairing-pin-input">{$t('p2pCa.join.pinLabel')}</label>
                                <input
                                    id="pairing-pin-input"
                                    type="text"
                                    class="code-input pin-input-field"
                                    placeholder={$t('p2pCa.join.pinPlaceholder')}
                                    maxlength="64"
                                    bind:value={inputPairingPin}
                                />
                                <span class="input-hint">{$t('p2pCa.join.pinHint')}</span>
                            </div>
                            <div class="form-group">
                                <label for="pairing-device-name">{$t('p2pCa.join.nameLabel')}</label>
                                <input
                                    id="pairing-device-name"
                                    type="text"
                                    class="code-input"
                                    placeholder={$t('p2pCa.join.namePlaceholder')}
                                    maxlength="60"
                                    bind:value={inputDeviceName}
                                />
                            </div>
                            <div class="action-row">
                                <Button
                                    size="sm"
                                    variant="primary"
                                    disabled={$pairingState.loading}
                                    on:click={handleJoinPairing}
                                >
                                    {$pairingState.loading ? $t('p2pCa.join.connecting') : $t('p2pCa.join.request')}
                                </Button>
                            </div>
                        </div>
                    {:else if pairingSubMode === 'lan'}
                        <div class="lan-pane">
                            <div class="lan-header-row">
                                <span class="lan-desc">{$t('p2pCa.lan.desc')}</span>
                                <Button
                                    size="sm"
                                    variant="secondary"
                                    disabled={$pairingState.lanLoading}
                                    on:click={() => pairingState.fetchLanNeighbors()}
                                >
                                    {$pairingState.lanLoading ? $t('p2pCa.lan.scanning') : $t('p2pCa.lan.rescan')}
                                </Button>
                            </div>
                            <div class="lan-list">
                                {#if $pairingState.lanNeighbors.length === 0}
                                    <div class="empty-lan">
                                        <p>{$t('p2pCa.lan.none')}</p>
                                    </div>
                                {:else}
                                    {#each $pairingState.lanNeighbors as neighbor}
                                        <div class="lan-item">
                                            <div class="lan-item-info">
                                                <div class="lan-title-row">
                                                    <strong>{neighbor.name || $t('p2pCa.lan.unnamed')}</strong>
                                                    {#if neighbor.is_trusted}
                                                        <Badge size="sm" variant="success">{$t('p2pCa.lan.trusted')}</Badge>
                                                    {:else if neighbor.is_contact}
                                                        <Badge size="sm" variant="info">{$t('p2pCa.lan.contact')}</Badge>
                                                    {:else}
                                                        <Badge size="sm" variant="secondary">{$t('p2pCa.lan.neighbor')}</Badge>
                                                    {/if}
                                                </div>
                                                <span class="monospace lan-endpoint" title={neighbor.endpoint_id}>
                                                    {neighbor.endpoint_id.slice(0, 20)}...{neighbor.endpoint_id.slice(-8)}
                                                </span>
                                            </div>
                                            <div class="lan-action">
                                                {#if neighbor.is_trusted}
                                                    <span class="text-muted text-xs">{$t('p2pCa.lan.alreadyTrusted')}</span>
                                                {:else}
                                                    <Button
                                                        size="sm"
                                                        variant="primary"
                                                        on:click={() => handleQuickPairLan(neighbor)}
                                                    >
                                                        {$t('p2pCa.lan.quickPair')}
                                                    </Button>
                                                {/if}
                                            </div>
                                        </div>
                                    {/each}
                                {/if}
                            </div>
                        </div>
                    {/if}
                </div>
            {:else if activeTab === 'issue'}
                <div class="tab-pane">
                    <div class="info-banner">
                        <strong>{$t('p2pCa.issue.title')}</strong>
                        <p>
                            {$t('p2pCa.issue.descBefore')} <strong>{$t('p2pCa.issue.founder')}</strong>.
                        </p>
                    </div>

                    {#if $caState.status.ca_pubkey}
                        <div class="field-group">
                            <span class="field-label">{$t('p2pCa.issue.ownKey')}</span>
                            <div class="hex-box">
                                <code>{$caState.status.ca_pubkey}</code>
                                <button
                                    type="button"
                                    class="copy-btn"
                                    on:click={() => copyToClipboard($caState.status.ca_pubkey)}
                                >
                                    {$t('p2pCa.copy')}
                                </button>
                            </div>
                        </div>
                    {/if}

                    <div class="field-group">
                        <label for="member-endpoint-input" class="field-label">{$t('p2pCa.issue.memberLabel')}</label>
                        <input
                            id="member-endpoint-input"
                            type="text"
                            bind:value={memberEndpointId}
                            class="text-input"
                            placeholder={$t('p2pCa.issue.memberPlaceholder')}
                        />
                    </div>

                    <div class="action-row">
                        <Button size="sm" variant="primary" on:click={handleIssueCert}>
                            {$t('p2pCa.issue.button')}
                        </Button>
                    </div>

                    {#if issuedCertJson}
                        <div class="result-box">
                            <div class="result-header">
                                <span>{$t('p2pCa.issue.result')}</span>
                                <button
                                    type="button"
                                    class="copy-btn"
                                    on:click={() => copyToClipboard(issuedCertJson)}
                                >
                                    {copyNotice || $t('p2pCa.issue.copyJson')}
                                </button>
                            </div>
                            <pre class="json-output"><code>{issuedCertJson}</code></pre>
                        </div>
                    {/if}
                </div>
            {:else if activeTab === 'trusted'}
                <div class="tab-pane">
                    <div class="info-banner">
                        <strong>{$t('p2pCa.trusted.title')}</strong>
                        <p>
                            {$t('p2pCa.trusted.desc')}
                        </p>
                    </div>

                    <div class="add-ca-row">
                        <input
                            type="text"
                            bind:value={newCaPubkey}
                            class="text-input"
                            placeholder={$t('p2pCa.trusted.placeholder')}
                        />
                        <Button size="sm" variant="primary" on:click={handleAddTrustedCa}>
                            {$t('p2pCa.trusted.add')}
                        </Button>
                    </div>

                    <div class="trusted-list">
                        {#if !$caState.status.trusted_ca_pubkeys || !$caState.status.trusted_ca_pubkeys.length}
                            <div class="empty-state">
                                {$t('p2pCa.trusted.empty')}
                            </div>
                        {:else}
                            {#each $caState.status.trusted_ca_pubkeys as key (key)}
                                <div class="trusted-row">
                                    <div class="trusted-info">
                                        <span class="shield-icon">🛡️</span>
                                        <code class="trusted-key">{key}</code>
                                    </div>
                                    <button
                                        type="button"
                                        class="remove-btn"
                                        title={$t('p2pCa.trusted.revokeTitle')}
                                        on:click={() => handleRemoveTrustedCa(key)}
                                    >
                                        {$t('p2pCa.trusted.revoke')}
                                    </button>
                                </div>
                            {/each}
                        {/if}
                    </div>
                </div>
            {:else if activeTab === 'mailbox'}
                <div class="tab-pane">
                    <div class="info-banner">
                        <strong>{$t('p2pCa.mailbox.title')}</strong>
                        <p>
                            {$t('p2pCa.mailbox.desc')}
                        </p>
                    </div>

                    {#if $caState.diagnostics}
                        <div class="status-cards">
                            <div class="status-card">
                                <span class="card-label">{$t('p2pCa.mailbox.outbox')}</span>
                                <div class="card-value">
                                    <span class="metric-num">{$caState.diagnostics.outbox_count}</span>
                                    <span class="metric-unit">{$t('p2pCa.mailbox.pending')}</span>
                                </div>
                                <p class="card-hint">{$t('p2pCa.mailbox.outboxHint')}</p>
                            </div>
                            <div class="status-card">
                                <span class="card-label">{$t('p2pCa.mailbox.inbox')}</span>
                                <div class="card-value">
                                    <span class="metric-num">{$caState.diagnostics.inbox_pending}</span>
                                    <span class="metric-unit">{$t('p2pCa.mailbox.queued')}</span>
                                </div>
                                <p class="card-hint">{$t('p2pCa.mailbox.inboxHint')}</p>
                            </div>
                            <div class="status-card">
                                <span class="card-label">{$t('p2pCa.mailbox.disk')}</span>
                                <div class="card-value">
                                    <span class="metric-num">{$caState.diagnostics.disk_formatted}</span>
                                </div>
                                <p class="card-hint">{$t('p2pCa.mailbox.diskHint')}</p>
                            </div>
                            <div class="status-card">
                                <span class="card-label">{$t('p2pCa.mailbox.health')}</span>
                                <div class="card-value">
                                    {#if $caState.diagnostics.health === 'healthy'}
                                        <Badge size="sm" variant="success">{$t('p2pCa.mailbox.healthy')}</Badge>
                                    {:else if $caState.diagnostics.health === 'warning'}
                                        <Badge size="sm" variant="warning">{$t('p2pCa.mailbox.warning')}</Badge>
                                    {:else}
                                        <Badge size="sm" variant="danger">{$t('p2pCa.mailbox.critical')}</Badge>
                                    {/if}
                                </div>
                                <p class="card-hint">{$t('p2pCa.mailbox.healthHint')}</p>
                            </div>
                        </div>

                        {#if $caState.diagnostics.app_distribution && Object.keys($caState.diagnostics.app_distribution).length > 0}
                            <div class="field-group">
                                <span class="field-label">{$t('p2pCa.mailbox.dist')}</span>
                                <div class="dist-tags">
                                    {#each Object.entries($caState.diagnostics.app_distribution) as [appName, count]}
                                        <span class="dist-tag">
                                            <strong>{appName}</strong>: {count}
                                        </span>
                                    {/each}
                                </div>
                            </div>
                        {/if}
                    {:else}
                        <div class="empty-state">{$t('p2pCa.mailbox.loading')}</div>
                    {/if}

                    <div class="compact-box">
                        <div class="compact-desc">
                            <strong>{$t('p2pCa.compact.title')}</strong>
                            <p>{$t('p2pCa.compact.desc')}</p>
                        </div>
                        <Button
                            size="sm"
                            variant="primary"
                            disabled={compacting}
                            on:click={handleCompactMailbox}
                        >
                            {compacting ? $t('p2pCa.compact.processing') : $t('p2pCa.compact.button')}
                        </Button>
                    </div>
                </div>
            {/if}
        </div>
    </div>
</Modal>

<style>
    .ca-dialog {
        width: min(38rem, 95vw);
        max-height: 85vh;
        display: flex;
        flex-direction: column;
        border-radius: var(--dlabsos-radius-xl, 14px);
        border: 1px solid var(--dlabsos-surface-border, rgba(0, 0, 0, 0.1));
        background: var(--dlabsos-surface, #ffffff);
        backdrop-filter: blur(8px);
        box-shadow: 0 24px 48px -12px rgba(15, 23, 42, 0.35);
        padding: 1.1rem 1.25rem;
        box-sizing: border-box;
    }
    .ca-dialog-header {
        display: flex;
        align-items: flex-start;
        justify-content: space-between;
        margin-bottom: 0.8rem;
    }
    .header-left h2 {
        font-size: 1.05rem;
        font-weight: 600;
        color: var(--dlabsos-text, #0f172a);
        margin: 0;
    }
    .header-desc {
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted, #64748b);
    }
    .close-btn {
        background: transparent;
        border: none;
        color: var(--dlabsos-text-muted, #94a3b8);
        cursor: pointer;
        font-size: 1rem;
        padding: 0.2rem 0.4rem;
        border-radius: 4px;
    }
    .close-btn:hover {
        background: rgba(0, 0, 0, 0.05);
        color: var(--dlabsos-text, #0f172a);
    }
    .ca-nav-tabs {
        display: flex;
        gap: 0.35rem;
        border-bottom: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.08));
        padding-bottom: 0.5rem;
        margin-bottom: 0.75rem;
    }
    .tab-btn {
        background: transparent;
        border: none;
        font-size: 0.75rem;
        font-weight: 500;
        color: var(--dlabsos-text-muted, #64748b);
        padding: 0.3rem 0.65rem;
        border-radius: 6px;
        cursor: pointer;
        transition: all 0.15s ease;
    }
    .tab-btn.is-active {
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.06));
        color: var(--dlabsos-text, #0f172a);
        font-weight: 600;
    }
    .alert-box {
        font-size: 0.72rem;
        padding: 0.45rem 0.7rem;
        border-radius: 6px;
        margin-bottom: 0.65rem;
    }
    .alert-error {
        background: rgba(239, 68, 68, 0.1);
        color: var(--dlabsos-danger, #ef4444);
        border: 1px solid rgba(239, 68, 68, 0.2);
    }
    .alert-success {
        background: rgba(16, 185, 129, 0.1);
        color: #059669;
        border: 1px solid rgba(16, 185, 129, 0.2);
    }
    .ca-dialog-body {
        overflow-y: auto;
        flex: 1;
        min-height: 250px;
    }
    .tab-pane {
        display: flex;
        flex-direction: column;
        gap: 0.85rem;
    }
    .status-cards {
        display: grid;
        grid-template-columns: 1fr 1fr;
        gap: 0.75rem;
    }
    .status-card {
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.02));
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.06));
        border-radius: 8px;
        padding: 0.75rem;
        display: flex;
        flex-direction: column;
        gap: 0.35rem;
    }
    .card-label {
        font-size: 0.68rem;
        font-weight: 500;
        color: var(--dlabsos-text-muted, #64748b);
    }
    .card-value {
        display: flex;
        align-items: center;
        gap: 0.4rem;
    }
    .card-hint {
        font-size: 0.65rem;
        color: var(--dlabsos-text-muted, #64748b);
        margin: 0;
        line-height: 1.35;
    }
    .hex-snippet {
        font-family: monospace;
        font-size: 0.62rem;
        background: rgba(0, 0, 0, 0.04);
        padding: 0.2rem 0.35rem;
        border-radius: 4px;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .import-section {
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.02));
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.06));
        border-radius: 8px;
        padding: 0.85rem;
        display: flex;
        flex-direction: column;
        gap: 0.45rem;
    }
    .import-section h3 {
        margin: 0;
        font-size: 0.82rem;
        font-weight: 600;
        color: var(--dlabsos-text, #0f172a);
    }
    .section-hint {
        font-size: 0.68rem;
        color: var(--dlabsos-text-muted, #64748b);
        margin: 0;
    }
    .info-banner {
        background: rgba(2, 132, 199, 0.08);
        border: 1px solid rgba(2, 132, 199, 0.15);
        border-radius: 6px;
        padding: 0.6rem 0.75rem;
        font-size: 0.72rem;
        color: #0369a1;
        line-height: 1.4;
    }
    .info-banner p {
        margin: 0.2rem 0 0;
        font-size: 0.68rem;
        color: #075985;
    }
    .field-group {
        display: flex;
        flex-direction: column;
        gap: 0.3rem;
    }
    .field-label {
        font-size: 0.72rem;
        font-weight: 500;
        color: var(--dlabsos-text, #0f172a);
    }
    .hex-box {
        display: flex;
        align-items: center;
        gap: 0.4rem;
        background: rgba(0, 0, 0, 0.04);
        padding: 0.35rem 0.5rem;
        border-radius: 6px;
    }
    .hex-box code {
        font-size: 0.65rem;
        flex: 1;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .text-input {
        width: 100%;
        font-size: 0.75rem;
        border: 1px solid var(--dlabsos-border, #cbd5e1);
        border-radius: 6px;
        padding: 0.4rem 0.6rem;
        box-sizing: border-box;
        background: var(--dlabsos-surface, #ffffff);
        color: var(--dlabsos-text, #0f172a);
    }
    .code-textarea {
        width: 100%;
        font-family: monospace;
        font-size: 0.68rem;
        border: 1px solid var(--dlabsos-border, #cbd5e1);
        border-radius: 6px;
        padding: 0.45rem 0.6rem;
        box-sizing: border-box;
        background: var(--dlabsos-surface, #ffffff);
        color: var(--dlabsos-text, #0f172a);
    }
    .action-row {
        display: flex;
        justify-content: flex-end;
    }
    .copy-btn {
        background: transparent;
        border: 1px solid var(--dlabsos-border, #cbd5e1);
        font-size: 0.65rem;
        padding: 0.15rem 0.45rem;
        border-radius: 4px;
        cursor: pointer;
        color: var(--dlabsos-text, #0f172a);
    }
    .copy-btn:hover {
        background: rgba(0, 0, 0, 0.06);
    }
    .result-box {
        display: flex;
        flex-direction: column;
        gap: 0.3rem;
        background: #0f172a;
        color: #e2e8f0;
        border-radius: 6px;
        padding: 0.6rem 0.75rem;
    }
    .result-header {
        display: flex;
        justify-content: space-between;
        align-items: center;
        font-size: 0.68rem;
        color: #94a3b8;
    }
    .json-output {
        margin: 0;
        font-size: 0.65rem;
        max-height: 160px;
        overflow-y: auto;
    }
    .add-ca-row {
        display: flex;
        gap: 0.45rem;
    }
    .trusted-list {
        display: flex;
        flex-direction: column;
        gap: 0.35rem;
    }
    .empty-state {
        text-align: center;
        padding: 2rem 1rem;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted, #64748b);
    }
    .trusted-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 0.45rem 0.6rem;
        border-radius: 6px;
        background: var(--dlabsos-surface, #ffffff);
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.08));
    }
    .trusted-info {
        display: flex;
        align-items: center;
        gap: 0.45rem;
        flex: 1;
        overflow: hidden;
    }
    .shield-icon {
        font-size: 0.8rem;
    }
    .trusted-key {
        font-size: 0.65rem;
        overflow: hidden;
        text-overflow: ellipsis;
        white-space: nowrap;
    }
    .remove-btn {
        background: transparent;
        border: none;
        color: var(--dlabsos-danger, #ef4444);
        cursor: pointer;
        font-size: 0.68rem;
        padding: 0.15rem 0.4rem;
        border-radius: 4px;
    }
    .remove-btn:hover {
        background: rgba(239, 68, 68, 0.08);
    }
    .metric-num {
        font-size: 1.1rem;
        font-weight: 700;
        color: var(--dlabsos-text, #0f172a);
    }
    .metric-unit {
        font-size: 0.65rem;
        color: var(--dlabsos-text-muted, #64748b);
    }
    .dist-tags {
        display: flex;
        flex-wrap: wrap;
        gap: 0.35rem;
    }
    .dist-tag {
        font-size: 0.65rem;
        padding: 0.2rem 0.45rem;
        border-radius: 4px;
        background: rgba(0, 0, 0, 0.04);
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.06));
    }
    .compact-box {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 0.75rem;
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.02));
        border: 1px dashed var(--dlabsos-border, rgba(0, 0, 0, 0.15));
        border-radius: 8px;
        padding: 0.75rem 0.85rem;
    }
    .compact-desc strong {
        font-size: 0.75rem;
        color: var(--dlabsos-text, #0f172a);
    }
    .compact-desc p {
        font-size: 0.68rem;
        color: var(--dlabsos-text-muted, #64748b);
        margin: 0.15rem 0 0;
    }

    /* Live Pairing & LAN Discovery Styles */
    .pairing-mode-tabs {
        display: flex;
        gap: 0.35rem;
        margin-bottom: 0.75rem;
    }
    .subtab-btn {
        background: transparent;
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.1));
        border-radius: 6px;
        padding: 0.25rem 0.6rem;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted, #64748b);
        cursor: pointer;
        transition: all 0.15s ease;
    }
    .subtab-btn:hover {
        background: rgba(0, 0, 0, 0.03);
        color: var(--dlabsos-text, #0f172a);
    }
    .subtab-btn.is-active {
        background: var(--dlabsos-primary, #3b82f6);
        color: #ffffff;
        border-color: var(--dlabsos-primary, #3b82f6);
        font-weight: 600;
    }
    .pairing-host-card {
        display: flex;
        align-items: center;
        gap: 1.1rem;
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.02));
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.08));
        border-radius: 10px;
        padding: 0.9rem;
    }
    .pairing-qr-wrapper {
        width: 136px;
        height: 136px;
        flex-shrink: 0;
        display: flex;
        align-items: center;
        justify-content: center;
        background: #ffffff;
        border-radius: 8px;
        border: 1px solid rgba(0, 0, 0, 0.1);
        padding: 4px;
        box-shadow: 0 2px 6px rgba(0, 0, 0, 0.05);
    }
    .qr-code-img {
        width: 100%;
        height: 100%;
        object-fit: contain;
    }
    .qr-placeholder {
        font-size: 0.68rem;
        color: #94a3b8;
    }
    .pairing-details {
        flex: 1;
        display: flex;
        flex-direction: column;
        gap: 0.35rem;
    }
    .pairing-label {
        font-size: 0.72rem;
        font-weight: 600;
        color: var(--dlabsos-text, #0f172a);
    }
    .pin-display {
        display: flex;
        align-items: center;
        gap: 0.6rem;
    }
    .pin-digits {
        font-size: 1.6rem;
        font-weight: 800;
        letter-spacing: 0.25rem;
        font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
        color: var(--dlabsos-primary, #2563eb);
    }
    .copy-pin-btn {
        background: rgba(0, 0, 0, 0.05);
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.1));
        border-radius: 4px;
        padding: 0.2rem 0.5rem;
        font-size: 0.68rem;
        cursor: pointer;
        color: var(--dlabsos-text, #0f172a);
    }
    .copy-pin-btn:hover {
        background: rgba(0, 0, 0, 0.1);
    }
    .pairing-hint {
        font-size: 0.68rem;
        color: var(--dlabsos-text-muted, #64748b);
        margin: 0;
    }
    .host-actions {
        display: flex;
        gap: 0.4rem;
        margin-top: 0.3rem;
    }
    .pairing-consent-box {
        background: rgba(245, 158, 11, 0.08);
        border: 1px solid rgba(245, 158, 11, 0.3);
        border-radius: 8px;
        padding: 0.85rem;
        display: flex;
        flex-direction: column;
        gap: 0.45rem;
    }
    .consent-header {
        display: flex;
        align-items: center;
        gap: 0.5rem;
    }
    .consent-header h4 {
        margin: 0;
        font-size: 0.85rem;
        font-weight: 600;
        color: var(--dlabsos-text, #0f172a);
    }
    .consent-msg {
        font-size: 0.72rem;
        color: var(--dlabsos-text, #0f172a);
        margin: 0;
    }
    .consent-actions {
        display: flex;
        gap: 0.5rem;
        margin-top: 0.25rem;
    }
    .pairing-success-box {
        background: rgba(16, 185, 129, 0.08);
        border: 1px solid rgba(16, 185, 129, 0.3);
        border-radius: 8px;
        padding: 1rem;
        text-align: center;
        display: flex;
        flex-direction: column;
        align-items: center;
        gap: 0.4rem;
    }
    .pairing-success-box h4 {
        margin: 0;
        font-size: 0.9rem;
        color: var(--dlabsos-text, #0f172a);
    }
    .pairing-success-box p {
        margin: 0 0 0.5rem;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted, #64748b);
    }
    .join-pane {
        display: flex;
        flex-direction: column;
        gap: 0.7rem;
    }
    .pin-input-field {
        font-size: 1.1rem;
        letter-spacing: 0.15rem;
        font-weight: 700;
        text-align: center;
    }
    .lan-pane {
        display: flex;
        flex-direction: column;
        gap: 0.6rem;
    }
    .lan-header-row {
        display: flex;
        align-items: center;
        justify-content: space-between;
    }
    .lan-desc {
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted, #64748b);
    }
    .lan-list {
        display: flex;
        flex-direction: column;
        gap: 0.4rem;
        max-height: 240px;
        overflow-y: auto;
    }
    .empty-lan {
        padding: 1.25rem;
        text-align: center;
        font-size: 0.72rem;
        color: var(--dlabsos-text-muted, #94a3b8);
        border: 1px dashed var(--dlabsos-border, rgba(0, 0, 0, 0.1));
        border-radius: 6px;
    }
    .lan-item {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 0.5rem 0.7rem;
        background: var(--dlabsos-bg, rgba(0, 0, 0, 0.02));
        border: 1px solid var(--dlabsos-border, rgba(0, 0, 0, 0.07));
        border-radius: 6px;
    }
    .lan-item-info {
        display: flex;
        flex-direction: column;
        gap: 0.15rem;
    }
    .lan-title-row {
        display: flex;
        align-items: center;
        gap: 0.4rem;
        font-size: 0.75rem;
        color: var(--dlabsos-text, #0f172a);
    }
    .lan-endpoint {
        font-size: 0.65rem;
        color: var(--dlabsos-text-muted, #94a3b8);
    }
    .text-xs {
        font-size: 0.68rem;
    }
</style>
