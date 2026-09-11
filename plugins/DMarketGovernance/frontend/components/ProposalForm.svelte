<!--
  ProposalForm — dialog body (ctx.ui.dialog, chrome:true) langkah 1 ceremony
  (susun proposal, POST /root/proposals nyata via admin.createProposal).
  Admin TIDAK menandatangani di sini — tanda tangan dikumpulkan di
  CeremonyDetail lewat CLI governance:root:sign-share.

  kind="cert-issue" (terbit OperationalSignerCert/ResellerCert) TIDAK pakai
  form field kaya — payload.cert.root_signatures wajib SUDAH terisi (cert
  struct ditandatangani root SEBELUM dibungkus jadi governance event; belum ada
  mekanisme UI utk itu, lihat GovernanceCertIssueCommand) — operator siapkan
  JSON lengkap offline lalu upload/paste di sini, sama kontrak dgn
  --payload-file CLI.
-->
<script>
    import { onMount } from 'svelte';
    import { Button, Input, Textarea, FileDropzone, Field, Select, EmptyState } from '@dlabsos/ui';
    import InfoTooltip from '@dlabsos/kernel/components/InfoTooltip.svelte';

    export let kind;
    export let admin;
    export let close;

    // cert-revoke / cascade-revoke
    let certId = '';
    let reason = '';
    let certsLoading = true;

    // cert-issue
    let payloadJson = '';
    let payloadError = '';

    onMount(async () => {
        if (kind !== 'cert-issue') {
            await admin.loadActiveCerts();
            certsLoading = false;
        }
    });

    function readFile(files) {
        const file = files?.[0];
        if (!file) return;
        file.text().then((text) => (payloadJson = text));
    }

    async function submit() {
        let payload;
        if (kind === 'cert-issue') {
            try {
                payload = JSON.parse(payloadJson);
            } catch {
                payloadError = 'JSON tak valid.';
                return;
            }
            if (!payload?.cert?.root_signatures) {
                payloadError = 'payload.cert.root_signatures wajib ada — siapkan cert struct yang sudah ditandatangani root dulu (offline).';
                return;
            }
            payloadError = '';
        } else {
            if (!certId.trim() || !reason.trim()) return;
            payload = kind === 'cascade-revoke' ? { cert_id: certId, mode: 'all', reason } : { cert_id: certId, reason };
        }

        const proposal = await admin.createProposal({ kind, payload });
        if (proposal) close(proposal);
    }
</script>

<div class="dma-proposalform">
    {#if kind === 'cert-issue'}
        <p class="dma-form-hint">
            payload lengkap <code>{'{cert_type, cert:{...,"root_signatures":[...]}}'}</code> — cert
            struct wajib SUDAH ditandatangani root (di luar UI ini, gap arsitektur
            tercatat di dokumentasi). Upload atau tempel di bawah.
        </p>
        <FileDropzone accept=".json,application/json" label="Seret file payload JSON atau klik untuk memilih" on:files={(e) => readFile(e.detail)} />
        <Textarea rows={8} bind:value={payloadJson} placeholder={'{"cert_type":"operational-signer","cert":{...,"root_signatures":[...]}}'} />
        {#if payloadError}<p class="dma-form-error">{payloadError}</p>{/if}
    {:else if certsLoading}
        <p class="dma-form-hint">Memuat cert aktif…</p>
    {:else if admin.activeCerts.length === 0}
        <EmptyState
            icon="inbox"
            title="Belum ada cert aktif"
            description={'Terbitkan dulu lewat "+ OperationalSignerCert/ResellerCert" sebelum bisa mengajukan revoke.'}
        />
    {:else}
        <Field label="cert_id (target)" forId="dma-pp-certid">
            <Select
                id="dma-pp-certid"
                bind:value={certId}
                placeholder="Pilih cert…"
                options={admin.activeCerts.map((c) => ({ value: c.cert_id, label: `${c.cert_id} (${c.cert_type})` }))}
            />
        </Field>
        <Field label="Alasan (reason_code, tercatat di event)" forId="dma-pp-reason">
            <Textarea id="dma-pp-reason" rows={2} bind:value={reason} placeholder="compromise / key bocor / signer nonaktif" />
        </Field>
    {/if}

    <p class="dma-form-hint">
        Admin TIDAK menandatangani di sini. Setelah diajukan, tiap root holder
        menandatangani di sisinya sendiri, lalu hasilnya diimpor di halaman ceremony
        berikutnya.
        <InfoTooltip text="Tanda tangan dikumpulkan lewat proses offline per root holder — passphrase root tak pernah lewat panel ini." />
    </p>

    <div class="dma-form-actions">
        <Button type="button" on:click={() => close()}>Batal</Button>
        <Button
            type="submit"
            variant="primary"
            disabled={kind !== 'cert-issue' && (certsLoading || admin.activeCerts.length === 0)}
            on:click={submit}
        >
            Ajukan Proposal → Kumpulkan Tanda Tangan
        </Button>
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dma-proposalform { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); max-width: 28rem; }
        .dma-form-hint { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); }
        .dma-form-error { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-danger); }
        .dma-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
