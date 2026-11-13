<script>
    import { onMount, onDestroy } from 'svelte';
    import { Modal, Button, Badge } from '@dlabsos/ui';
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
            formSuccess = 'Sesi pairing dibuat. PIN aktif selama 5 menit.';
        } catch (e) {
            formError = e.message || 'Gagal membuat sesi pairing.';
        }
    }

    async function handleJoinPairing() {
        resetNotices();
        const pinOrToken = inputPairingPin.trim();
        if (!pinOrToken) {
            formError = 'PIN 6-digit atau token sesi wajib diisi.';
            return;
        }

        const endpointId = $caState.status?.member_endpoint_id || '';
        if (!endpointId) {
            formError = 'Identitas endpoint lokal belum siap. Tunggu beberapa saat.';
            return;
        }

        try {
            await pairingState.joinSession(pinOrToken, {
                endpoint_id: endpointId,
                name: inputDeviceName.trim() || 'Perangkat Workspace',
                ca_pubkey: $caState.status?.ca_pubkey || null,
            });
            formSuccess = 'Permintaan pairing berhasil dikirim ke host! Menunggu persetujuan...';
            inputPairingPin = '';
        } catch (e) {
            formError = e.message || 'Gagal menghubungkan pairing.';
        }
    }

    async function handleConfirmPairing(approve) {
        resetNotices();
        const session = $pairingState.activeSession;
        if (!session?.token) return;

        try {
            await pairingState.confirmSession(session.token, approve);
            if (approve) {
                formSuccess = 'Pairing disetujui! Perangkat kini terhubung sebagai trusted contact.';
                caState.loadStatus().catch(() => {});
            } else {
                formSuccess = 'Permintaan pairing ditolak.';
            }
        } catch (e) {
            formError = e.message || 'Gagal memproses konfirmasi.';
        }
    }

    async function handleCancelPairing() {
        resetNotices();
        const session = $pairingState.activeSession;
        if (session?.token) {
            await pairingState.cancelSession(session.token);
            formSuccess = 'Sesi pairing dibatalkan.';
        }
    }

    async function handleQuickPairLan(neighbor) {
        resetNotices();
        if (neighbor.is_trusted) {
            formSuccess = 'Perangkat ini sudah menjadi trusted peer.';
            return;
        }

        const endpointId = $caState.status?.member_endpoint_id || '';
        if (!endpointId) {
            formError = 'Identitas endpoint lokal belum siap.';
            return;
        }

        try {
            formSuccess = `Memulai permintaan pairing ke ${neighbor.name || neighbor.endpoint_id.slice(0, 12)}...`;
            // Host creates session and auto-shares
            const session = await pairingState.createSession(`Pairing LAN: ${neighbor.name || 'Neighbor'}`);
            pairingSubMode = 'host';
        } catch (e) {
            formError = e.message || 'Gagal memulai pairing LAN.';
        }
    }

    async function handleAddTrustedCa() {
        resetNotices();
        const key = newCaPubkey.trim();
        if (!key || key.length !== 64 || !/^[0-9a-f]{64}$/i.test(key)) {
            formError = 'Public key CA wajib 64 karakter heksadesimal.';
            return;
        }
        try {
            await caState.addTrustedCa(key);
            newCaPubkey = '';
            formSuccess = 'CA pubkey berhasil ditambahkan ke daftar tepercaya.';
        } catch (e) {
            formError = e.message || 'Gagal menambahkan CA tepercaya.';
        }
    }

    async function handleRemoveTrustedCa(key) {
        resetNotices();
        try {
            await caState.removeTrustedCa(key);
            formSuccess = 'CA pubkey berhasil dicabut dari daftar tepercaya.';
        } catch (e) {
            formError = e.message || 'Gagal mencabut CA tepercaya.';
        }
    }

    async function handleIssueCert() {
        resetNotices();
        const id = memberEndpointId.trim();
        if (!id || id.length !== 64 || !/^[0-9a-f]{64}$/i.test(id)) {
            formError = 'Endpoint ID anggota wajib 64 karakter heksadesimal.';
            return;
        }
        try {
            const cert = await caState.issueCert(id);
            issuedCertJson = JSON.stringify(cert, null, 2);
            formSuccess = 'Sertifikat keanggotaan berhasil diterbitkan.';
        } catch (e) {
            formError = e.message || 'Gagal menerbitkan sertifikat.';
        }
    }

    async function handleImportCert() {
        resetNotices();
        if (!importCertJson.trim()) {
            formError = 'Payload JSON sertifikat tidak boleh kosong.';
            return;
        }
        try {
            const cert = JSON.parse(importCertJson.trim());
            if (!cert.payload || !cert.signature || !cert.ca_pubkey) {
                formError = 'Format sertifikat tidak valid (membutuhkan payload, signature, ca_pubkey).';
                return;
            }
            await caState.importCert(cert);
            importCertJson = '';
            formSuccess = 'Sertifikat keanggotaan berhasil diimpor ke node.';
        } catch (e) {
            formError = e.message || 'Gagal mengimpor sertifikat.';
        }
    }

    async function copyToClipboard(text) {
        try {
            await navigator.clipboard.writeText(text);
            copyNotice = 'Tersalin ke clipboard!';
            setTimeout(() => { copyNotice = ''; }, 2500);
        } catch {
            copyNotice = 'Gagal menyalin.';
        }
    }

    async function handleCompactMailbox() {
        resetNotices();
        compacting = true;
        try {
            const res = await caState.compactMailbox({ dry_run: false });
            formSuccess = `Kompaksi selesai: ${res.files_removed} berkas dibersihkan (${res.bytes_freed_formatted} dibebaskan).`;
        } catch (e) {
            formError = e.message || 'Gagal menjalankan kompaksi.';
        } finally {
            compacting = false;
        }
    }
</script>

<Modal bare shadow={false} draggable={false} label="Kepercayaan P2P & CA Komunitas" on:backdrop={onClose}>
    <div class="ca-dialog">
        <header class="ca-dialog-header">
            <div class="header-left">
                <h2>Kepercayaan P2P & CA Komunitas</h2>
                <span class="header-desc">Kelola identitas terverifikasi dan batasan komunitas mesh P2P</span>
            </div>
            <button type="button" class="close-btn" aria-label="Tutup" on:click={onClose}>✕</button>
        </header>

        <div class="ca-nav-tabs">
            <button
                type="button"
                class="tab-btn"
                class:is-active={activeTab === 'status'}
                on:click={() => { activeTab = 'status'; resetNotices(); }}
            >
                Sertifikat Node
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
                Live Pairing & QR
            </button>
            <button
                type="button"
                class="tab-btn"
                class:is-active={activeTab === 'issue'}
                on:click={() => { activeTab = 'issue'; resetNotices(); }}
            >
                Terbitkan Sertifikat
            </button>
            <button
                type="button"
                class="tab-btn"
                class:is-active={activeTab === 'trusted'}
                on:click={() => { activeTab = 'trusted'; resetNotices(); }}
            >
                Root CA Tepercaya
            </button>
            <button
                type="button"
                class="tab-btn"
                class:is-active={activeTab === 'mailbox'}
                on:click={() => { activeTab = 'mailbox'; resetNotices(); caState.loadDiagnostics().catch(() => {}); }}
            >
                Antrean & Mailbox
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
                            <span class="card-label">Peran Komunitas Node</span>
                            <div class="card-value">
                                {#if $caState.status.is_founder}
                                    <Badge size="sm" variant="primary">CA Founder</Badge>
                                {:else}
                                    <Badge size="sm" variant="neutral">Node Anggota Biasa</Badge>
                                {/if}
                            </div>
                            <p class="card-hint">
                                {$caState.status.is_founder
                                    ? 'Node ini memegang kunci CA lokal dan dapat menandatangani sertifikat keanggotaan.'
                                    : 'Node ini bukan founder. Sertifikat keanggotaan diperoleh dari founder komunitas.'}
                            </p>
                        </div>

                        <div class="status-card">
                            <span class="card-label">Status Keanggotaan</span>
                            <div class="card-value">
                                {#if $caState.status.has_member_cert}
                                    <Badge size="sm" variant="success">Sertifikat Aktif</Badge>
                                {:else}
                                    <Badge size="sm" variant="warning">Belum Memiliki Sertifikat</Badge>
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
                        <h3>Impor Sertifikat Komunitas</h3>
                        <p class="section-hint">
                            Tempelkan payload JSON sertifikat yang diberikan oleh Founder komunitas untuk mengaktifkan keanggotaan node ini.
                        </p>
                        <textarea
                            bind:value={importCertJson}
                            class="code-textarea"
                            rows="4"
                            placeholder="Tempel JSON sertifikat (payload, signature, ca_pubkey)..."
                        ></textarea>
                        <div class="action-row">
                            <Button size="sm" variant="primary" on:click={handleImportCert}>
                                Pasang Sertifikat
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
                            Tampilkan PIN & QR
                        </button>
                        <button
                            type="button"
                            class="subtab-btn"
                            class:is-active={pairingSubMode === 'join'}
                            on:click={() => { pairingSubMode = 'join'; resetNotices(); }}
                        >
                            Hubungkan via PIN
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
                            Tetangga LAN ({$pairingState.lanNeighbors.length})
                        </button>
                    </div>

                    {#if pairingSubMode === 'host'}
                        {#if $pairingState.activeSession}
                            {#if $pairingState.activeSession.status === 'requested' && $pairingState.activeSession.client}
                                <div class="pairing-consent-box">
                                    <div class="consent-header">
                                        <Badge size="sm" variant="warning">Permintaan Masuk</Badge>
                                        <h4>Konfirmasi Perangkat Baru</h4>
                                    </div>
                                    <p class="consent-msg">
                                        Perangkat <strong>{$pairingState.activeSession.client.name}</strong> 
                                        (<span class="monospace">{$pairingState.activeSession.client.endpoint_id.slice(0, 16)}...</span>)
                                        ingin terhubung dan bertukar kepercayaan mutual.
                                    </p>
                                    <div class="consent-actions">
                                        <Button size="sm" variant="success" on:click={() => handleConfirmPairing(true)}>
                                            Izinkan & Percayai
                                        </Button>
                                        <Button size="sm" variant="secondary" on:click={() => handleConfirmPairing(false)}>
                                            Tolak
                                        </Button>
                                    </div>
                                </div>
                            {:else if $pairingState.activeSession.status === 'approved'}
                                <div class="pairing-success-box">
                                    <Badge size="sm" variant="success">Berhasil Terhubung</Badge>
                                    <h4>Pairing Selesai!</h4>
                                    <p>Perangkat sekarang telah menjadi <strong>Trusted Peer</strong>.</p>
                                    <Button size="sm" variant="primary" on:click={handleCreatePairingSession}>
                                        Buat Sesi Baru
                                    </Button>
                                </div>
                            {:else}
                                <div class="pairing-host-card">
                                    <div class="pairing-qr-wrapper">
                                        {#if $pairingState.activeSession.qr_image_url}
                                            <img
                                                src={$pairingState.activeSession.qr_image_url}
                                                alt="QR Code Pairing"
                                                class="qr-code-img"
                                            />
                                        {:else}
                                            <div class="qr-placeholder">Membuat QR...</div>
                                        {/if}
                                    </div>
                                    <div class="pairing-details">
                                        <span class="pairing-label">PIN Pairing 6-Digit (Berlaku 5 Menit):</span>
                                        <div class="pin-display">
                                            <span class="pin-digits">{$pairingState.activeSession.pin}</span>
                                            <button
                                                type="button"
                                                class="copy-pin-btn"
                                                title="Salin PIN"
                                                on:click={() => copyToClipboard($pairingState.activeSession.pin)}
                                            >
                                                Salin
                                            </button>
                                        </div>
                                        <p class="pairing-hint">
                                            Buka DLabsOS di laptop atau perangkat lain, pilih tab <em>Hubungkan via PIN</em> atau scan QR di atas.
                                        </p>
                                        <div class="host-actions">
                                            <Button size="sm" variant="secondary" on:click={handleCreatePairingSession}>
                                                Segarkan PIN
                                            </Button>
                                            <Button size="sm" variant="secondary" on:click={handleCancelPairing}>
                                                Batal
                                            </Button>
                                        </div>
                                    </div>
                                </div>
                            {/if}
                        {:else}
                            <div class="empty-state">
                                <p>Belum ada sesi pairing aktif.</p>
                                <Button size="sm" variant="primary" on:click={handleCreatePairingSession}>
                                    Buat Sesi Pairing
                                </Button>
                            </div>
                        {/if}
                    {:else if pairingSubMode === 'join'}
                        <div class="join-pane">
                            <div class="form-group">
                                <label for="pairing-pin-input">PIN 6-Digit dari Host</label>
                                <input
                                    id="pairing-pin-input"
                                    type="text"
                                    class="code-input pin-input-field"
                                    placeholder="Contoh: 748291"
                                    maxlength="64"
                                    bind:value={inputPairingPin}
                                />
                                <span class="input-hint">Masukkan 6 digit angka yang muncul di layar host atau tempelkan token sesi.</span>
                            </div>
                            <div class="form-group">
                                <label for="pairing-device-name">Nama Perangkat Ini</label>
                                <input
                                    id="pairing-device-name"
                                    type="text"
                                    class="code-input"
                                    placeholder="Contoh: MacBook Air Pribadi"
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
                                    {$pairingState.loading ? 'Menghubungkan...' : 'Minta Izin Pairing'}
                                </Button>
                            </div>
                        </div>
                    {:else if pairingSubMode === 'lan'}
                        <div class="lan-pane">
                            <div class="lan-header-row">
                                <span class="lan-desc">Perangkat tetangga yang terdeteksi via mDNS di jaringan lokal:</span>
                                <Button
                                    size="sm"
                                    variant="secondary"
                                    disabled={$pairingState.lanLoading}
                                    on:click={() => pairingState.fetchLanNeighbors()}
                                >
                                    {$pairingState.lanLoading ? 'Memindai...' : 'Pindai Ulang'}
                                </Button>
                            </div>
                            <div class="lan-list">
                                {#if $pairingState.lanNeighbors.length === 0}
                                    <div class="empty-lan">
                                        <p>Tidak ada tetangga lokal ditemukan di subnet ini.</p>
                                    </div>
                                {:else}
                                    {#each $pairingState.lanNeighbors as neighbor}
                                        <div class="lan-item">
                                            <div class="lan-item-info">
                                                <div class="lan-title-row">
                                                    <strong>{neighbor.name || 'Perangkat Tanpa Nama'}</strong>
                                                    {#if neighbor.is_trusted}
                                                        <Badge size="sm" variant="success">Trusted</Badge>
                                                    {:else if neighbor.is_contact}
                                                        <Badge size="sm" variant="info">Kontak</Badge>
                                                    {:else}
                                                        <Badge size="sm" variant="secondary">Tetangga LAN</Badge>
                                                    {/if}
                                                </div>
                                                <span class="monospace lan-endpoint" title={neighbor.endpoint_id}>
                                                    {neighbor.endpoint_id.slice(0, 20)}...{neighbor.endpoint_id.slice(-8)}
                                                </span>
                                            </div>
                                            <div class="lan-action">
                                                {#if neighbor.is_trusted}
                                                    <span class="text-muted text-xs">Sudah Terpercaya</span>
                                                {:else}
                                                    <Button
                                                        size="sm"
                                                        variant="primary"
                                                        on:click={() => handleQuickPairLan(neighbor)}
                                                    >
                                                        Pair Cepat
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
                        <strong>Penerbitan Sertifikat Keanggotaan Komunitas</strong>
                        <p>
                            Menerbitkan sertifikat keanggotaan bertanda tangan Ed25519 untuk rekan tim. Panggilan pertama otomatis menjadikan node ini sebagai <strong>Founder Komunitas</strong>.
                        </p>
                    </div>

                    {#if $caState.status.ca_pubkey}
                        <div class="field-group">
                            <span class="field-label">Public Key CA Node Ini:</span>
                            <div class="hex-box">
                                <code>{$caState.status.ca_pubkey}</code>
                                <button
                                    type="button"
                                    class="copy-btn"
                                    on:click={() => copyToClipboard($caState.status.ca_pubkey)}
                                >
                                    Salin
                                </button>
                            </div>
                        </div>
                    {/if}

                    <div class="field-group">
                        <label for="member-endpoint-input" class="field-label">Endpoint ID Anggota (64-char Hex):</label>
                        <input
                            id="member-endpoint-input"
                            type="text"
                            bind:value={memberEndpointId}
                            class="text-input"
                            placeholder="Contoh: a1b2c3d4... (64 hex characters)"
                        />
                    </div>

                    <div class="action-row">
                        <Button size="sm" variant="primary" on:click={handleIssueCert}>
                            Terbitkan Sertifikat
                        </Button>
                    </div>

                    {#if issuedCertJson}
                        <div class="result-box">
                            <div class="result-header">
                                <span>Sertifikat Terbit (JSON):</span>
                                <button
                                    type="button"
                                    class="copy-btn"
                                    on:click={() => copyToClipboard(issuedCertJson)}
                                >
                                    {copyNotice || 'Salin JSON'}
                                </button>
                            </div>
                            <pre class="json-output"><code>{issuedCertJson}</code></pre>
                        </div>
                    {/if}
                </div>
            {:else if activeTab === 'trusted'}
                <div class="tab-pane">
                    <div class="info-banner">
                        <strong>Daftar Root CA Tepercaya (`trusted_ca_pubkeys`)</strong>
                        <p>
                            Hanya peer yang membawa sertifikat terverifikasi oleh salah satu CA dalam daftar ini yang diakui sebagai anggota komunitas sah.
                        </p>
                    </div>

                    <div class="add-ca-row">
                        <input
                            type="text"
                            bind:value={newCaPubkey}
                            class="text-input"
                            placeholder="Masukkan CA Pubkey baru (64 hex characters)..."
                        />
                        <Button size="sm" variant="primary" on:click={handleAddTrustedCa}>
                            Tambah CA
                        </Button>
                    </div>

                    <div class="trusted-list">
                        {#if !$caState.status.trusted_ca_pubkeys || !$caState.status.trusted_ca_pubkeys.length}
                            <div class="empty-state">
                                Belum ada CA pubkey yang didaftarkan. Komunitas dalam status terbuka/tanpa filter CA.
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
                                        title="Cabut kepercayaan CA ini"
                                        on:click={() => handleRemoveTrustedCa(key)}
                                    >
                                        Cabut
                                    </button>
                                </div>
                            {/each}
                        {/if}
                    </div>
                </div>
            {:else if activeTab === 'mailbox'}
                <div class="tab-pane">
                    <div class="info-banner">
                        <strong>Pemantauan Antrean Store-and-Forward Mailbox</strong>
                        <p>
                            Pesan antar-node disimpan secara terenkripsi di disk lokal sampai peer tujuan tersambung dan mengonfirmasi penerimaan.
                        </p>
                    </div>

                    {#if $caState.diagnostics}
                        <div class="status-cards">
                            <div class="status-card">
                                <span class="card-label">Pesan Keluar (Outbox)</span>
                                <div class="card-value">
                                    <span class="metric-num">{$caState.diagnostics.outbox_count}</span>
                                    <span class="metric-unit">tertunda</span>
                                </div>
                                <p class="card-hint">Pesan yang sedang menunggu penerima online.</p>
                            </div>
                            <div class="status-card">
                                <span class="card-label">Pesan Masuk (Inbox)</span>
                                <div class="card-value">
                                    <span class="metric-num">{$caState.diagnostics.inbox_pending}</span>
                                    <span class="metric-unit">antrean</span>
                                </div>
                                <p class="card-hint">Pesan masuk yang siap dikuras oleh aplikasi.</p>
                            </div>
                            <div class="status-card">
                                <span class="card-label">Kapasitas Disk Terpakai</span>
                                <div class="card-value">
                                    <span class="metric-num">{$caState.diagnostics.disk_formatted}</span>
                                </div>
                                <p class="card-hint">Total ukuran file antrean lokal di disk.</p>
                            </div>
                            <div class="status-card">
                                <span class="card-label">Status Kesehatan</span>
                                <div class="card-value">
                                    {#if $caState.diagnostics.health === 'healthy'}
                                        <Badge size="sm" variant="success">Normal (Healthy)</Badge>
                                    {:else if $caState.diagnostics.health === 'warning'}
                                        <Badge size="sm" variant="warning">Antrean Tinggi</Badge>
                                    {:else}
                                        <Badge size="sm" variant="danger">Kritis</Badge>
                                    {/if}
                                </div>
                                <p class="card-hint">Indikator penumpukan pesan di antrean.</p>
                            </div>
                        </div>

                        {#if $caState.diagnostics.app_distribution && Object.keys($caState.diagnostics.app_distribution).length > 0}
                            <div class="field-group">
                                <span class="field-label">Distribusi Pesan per Aplikasi:</span>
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
                        <div class="empty-state">Memuat data diagnostik mailbox...</div>
                    {/if}

                    <div class="compact-box">
                        <div class="compact-desc">
                            <strong>Kompaksi & Pembersihan Antrean Usang</strong>
                            <p>Bersihkan berkas pesan kadaluarsa dan bebaskan kapasitas disk secara instan.</p>
                        </div>
                        <Button
                            size="sm"
                            variant="primary"
                            disabled={compacting}
                            on:click={handleCompactMailbox}
                        >
                            {compacting ? 'Memproses...' : 'Kompaksi Sekarang'}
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
