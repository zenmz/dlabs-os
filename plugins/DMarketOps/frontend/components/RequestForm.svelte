<!--
  RequestForm — Fase 1 "Ajukan", wizard 3 langkah (Identitas / Kewenangan /
  Passphrase). TIDAK ADA root ceremony di sini — cuma generate+wrap key MILIK
  PEMOHON SENDIRI (HotKeyVault, Argon2id+XChaCha20-Poly1305+machine-id, sama
  skema root share) lalu simpan baris request `pending`. Passphrase di sini
  passphrase KEY PEMEGANG CERT (punya pemohon), BUKAN root — root Council
  menandatangani terpisah di DMarket Governance > Antrean Ops.

  Wizard ini melayani KETIGA cert type; langkah 2 berubah bentuk mengikuti
  pilihan di langkah 1. not_before/not_after pakai <DateRangePicker>
  (kalender asli), bukan epoch mentah — dikonversi ke unix timestamp cuma saat
  submit. `prefill` (opsional) datang dari "Ajukan Ulang" di RequestDetail
  (request gagal) — SEMUA field kecuali cert_id (envelope HotKeyVault milik
  cert_id lama sudah terpakai & tak bisa dibuat ulang, generate() bakal
  ditolak — request `failed` juga tak bisa dihapus utk membebaskannya, lihat
  DMarketOpsController::destroy — jadi cert_id BARU wajib diketik ulang) dan
  passphrase (rahasia, tak pernah dibawa balik dari state manapun).

  Runes mode (bukan legacy `export let`) — WAJIB supaya `ops.status.capabilities`
  (context store) ikut terlacak reaktif di StepAuthority; legacy-mode versi
  lama sempat beku (compiler pakai $.untrack tanpa deep_read_state utk
  pembacaan context-store dari komponen non-runes, lihat
  [[feedback_svelte5-legacy-mode-reactivity]]) — capability list bisa permanen
  kosong kalau tab "Ajukan" dibuka sebelum GET /status selesai.
-->
<script>
    import { Button, Wizard } from '@dlabsos/ui';
    import { useDmarketOps } from '../context.js';
    import InfoTooltip from '@dlabsos/kernel/components/InfoTooltip.svelte';
    import StepIdentity from './StepIdentity.svelte';
    import StepAuthority from './StepAuthority.svelte';
    import StepResellerTerms from './StepResellerTerms.svelte';
    import StepPassphrase from './StepPassphrase.svelte';

    let { onCreated = () => {}, prefill = null } = $props();

    const { ctx, ops } = useDmarketOps();

    const NEVER_EXPIRE_EPOCH = 9999999999;

    const STEP_2_LABEL = {
        'operational-signer': 'Kewenangan',
        reseller: 'Ketentuan Reseller',
        'release-signer': 'Masa Berlaku',
    };

    function todayIso() {
        return new Date().toISOString().slice(0, 10);
    }

    function plusYearsIso(years) {
        const d = new Date();
        d.setFullYear(d.getFullYear() + years);
        return d.toISOString().slice(0, 10);
    }

    function dateToEpoch(iso) {
        return Math.floor(new Date(`${iso}T00:00:00Z`).getTime() / 1000);
    }

    let step = $state(0);

    let certType = $state(prefill?.cert_type ?? 'operational-signer');
    const STEPS = $derived(['Identitas', STEP_2_LABEL[certType] ?? 'Kewenangan', 'Passphrase']);

    // cert_id SENGAJA tak diprefill (lihat catatan di atas) — kosong memaksa
    // user mengetik id baru, bukan mengulang id yang envelope-nya sudah dipakai.
    let certId = $state('');
    let holderLabel = $state(prefill?.holder_label ?? '');
    let productScope = $state(prefill?.product_scope?.length ? prefill.product_scope.join(',') : '*');
    // Dedup via Set — prefill dari request lama semestinya tak pernah berisi
    // duplikat (server validasi enum saat store()), tapi {#each cap (cap)}
    // di CapabilityPicker pakai key=nilai, jadi duplikat = crash render.
    let capabilities = $state([...new Set(prefill?.cert_fields?.capabilities ?? ['license.issue', 'license.renew'])]);
    let quota = $state(prefill?.cert_fields?.quota ?? '');

    // Ketentuan reseller
    let allowedKinds = $state([...new Set(prefill?.cert_fields?.allowed_kinds ?? ['lifetime'])]);
    let baseQuota = $state(prefill?.cert_fields?.base_quota ?? 10);
    let maxSubscriptionDays = $state(prefill?.cert_fields?.max_subscription_days ?? '');
    let resellerAgreementHash = $state(prefill?.cert_fields?.reseller_agreement_hash ?? '');
    let displayNameHash = $state(prefill?.cert_fields?.display_name_hash ?? '');
    let fromDate = $state(prefill?.not_before ? new Date(prefill.not_before * 1000).toISOString().slice(0, 10) : todayIso());
    let toDate = $state(
        prefill?.not_after && prefill.not_after < NEVER_EXPIRE_EPOCH
            ? new Date(prefill.not_after * 1000).toISOString().slice(0, 10)
            : plusYearsIso(1)
    );
    let neverExpires = $state(prefill?.not_after === NEVER_EXPIRE_EPOCH);
    let passphrase = $state('');
    let passphraseConfirm = $state('');

    let submitting = $state(false);
    let stepError = $state('');

    function splitList(value) {
        return value.split(',').map((v) => v.trim()).filter(Boolean);
    }

    function validateStep(i) {
        if (i === 0) {
            if (!certId.trim()) return 'cert_id wajib diisi.';
        }
        if (i === 1) {
            if (splitList(productScope).length === 0) return 'product_scope wajib diisi (pakai `*` utk semua produk).';
            if (certType === 'operational-signer' && capabilities.length === 0) return 'Pilih minimal satu capability.';
            if (certType === 'reseller') {
                if (allowedKinds.length === 0) return 'Pilih minimal satu allowed_kind.';
                if (baseQuota === '' || Number(baseQuota) < 0) return 'base_quota wajib diisi (0 atau lebih).';
                if (!resellerAgreementHash.trim()) return 'reseller_agreement_hash wajib diisi.';
            }
            // Server menolak not_after == not_before (validasi `gt`, bukan `gte`).
            if (!neverExpires && toDate <= fromDate) return 'Tanggal "sampai" harus setelah "dari".';
        }
        return '';
    }

    /** Field spesifik tipe — cerminan `CertFieldSpec::build()` di server. */
    function certFieldsPayload() {
        if (certType === 'operational-signer') {
            return { capabilities, quota: quota === '' ? null : Number(quota) };
        }
        if (certType === 'reseller') {
            return {
                allowed_kinds: allowedKinds,
                base_quota: Number(baseQuota),
                max_subscription_days: maxSubscriptionDays === '' ? null : Number(maxSubscriptionDays),
                reseller_agreement_hash: resellerAgreementHash,
                display_name_hash: displayNameHash || null,
            };
        }
        return {};
    }

    function next() {
        stepError = validateStep(step);
        if (stepError) return;
        step = Math.min(step + 1, STEPS.length - 1);
    }

    function back() {
        stepError = '';
        step = Math.max(step - 1, 0);
    }

    async function submit() {
        if (submitting) return;
        stepError = validateStep(0) || validateStep(1);
        if (stepError) return;
        if (passphrase.length < 14) {
            stepError = 'Passphrase key pemegang cert minimal 14 karakter.';
            return;
        }
        if (passphrase !== passphraseConfirm) {
            stepError = 'Passphrase & konfirmasi tak cocok.';
            return;
        }

        const payload = {
            cert_type: certType,
            cert_id: certId,
            product_scope: splitList(productScope),
            ...certFieldsPayload(),
            not_before: dateToEpoch(fromDate),
            not_after: neverExpires ? NEVER_EXPIRE_EPOCH : dateToEpoch(toDate),
            holder_label: holderLabel || null,
            passphrase,
        };

        submitting = true;
        const created = await ops.createRequest(payload);
        submitting = false;
        if (created) {
            ctx?.ui?.toast?.({ message: `Request "${certId}" diajukan, key sudah terenkripsi — cek tab Antrean.`, variant: 'success' });
            certId = '';
            holderLabel = '';
            passphrase = '';
            passphraseConfirm = '';
            step = 0;
            onCreated();
        }
    }
</script>

<div class="dmo-page">
    <h2 class="dmo-page-title">
        Ajukan Signing Request
        <InfoTooltip text="Passphrase di langkah terakhir membungkus key pemegang cert BARU (milikmu sendiri), terikat ke mesin ini. Setelah diajukan, request menunggu Root Council menandatangani (DMarket Governance) sebelum cert benar-benar terbit." />
    </h2>
    <p class="dmo-hint">operational-signer · reseller · release-signer — terbit setelah Root Council menandatangani</p>
    {#if prefill}
        <p class="dmo-prefill-hint">
            Diisi ulang dari request "{prefill.cert_id}" yang gagal — beri <strong>cert_id baru</strong>, request lama tetap tersimpan sebagai jejak.
        </p>
    {/if}

    <Wizard steps={STEPS} current={step} />

    {#if stepError}<p class="dmo-form-error">{stepError}</p>{/if}

    <div class="dmo-step-card">
        {#if step === 0}
            <StepIdentity bind:certType bind:certId bind:holderLabel certTypeOptions={ops.status.cert_types} />
        {:else if step === 1}
            {#if certType === 'reseller'}
                <StepResellerTerms
                    bind:productScope
                    bind:allowedKinds
                    bind:baseQuota
                    bind:maxSubscriptionDays
                    bind:resellerAgreementHash
                    bind:displayNameHash
                    bind:fromDate
                    bind:toDate
                    bind:neverExpires
                    kindOptions={ops.status.license_kinds}
                />
            {:else}
                <StepAuthority
                    bind:productScope
                    bind:capabilities
                    capabilityOptions={ops.status.capabilities}
                    bind:quota
                    bind:fromDate
                    bind:toDate
                    bind:neverExpires
                    showAuthority={certType === 'operational-signer'}
                />
            {/if}
        {:else}
            <StepPassphrase
                bind:passphrase
                bind:passphraseConfirm
                summary={{ certType, certId, holderLabel, productScope, certFields: certFieldsPayload(), fromDate, toDate, neverExpires }}
            />
        {/if}
    </div>

    <div class="dmo-form-actions">
        {#if step > 0}
            <Button variant="ghost" type="button" on:click={back}>← Kembali</Button>
        {/if}
        {#if step < STEPS.length - 1}
            <Button variant="primary" type="button" on:click={next}>Lanjut: {STEPS[step + 1]} →</Button>
        {:else}
            <Button variant="primary" type="button" disabled={submitting} on:click={submit}>
                {submitting ? 'Mengajukan…' : 'Ajukan Request'}
            </Button>
        {/if}
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dmo-page { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); height: 100%; overflow: auto; }
        .dmo-page-title { margin: 0; font-size: var(--dlabsos-fs-lg); display: flex; align-items: center; }
        .dmo-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
        .dmo-prefill-hint { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); background: var(--dlabsos-surface-hover); border-radius: var(--dlabsos-radius-sm); padding: var(--dlabsos-space-2) var(--dlabsos-space-3); }
        .dmo-step-card { display: flex; flex-direction: column; gap: var(--dlabsos-space-3); padding: var(--dlabsos-space-4); border: 1px solid var(--dlabsos-panel-border); border-radius: var(--dlabsos-radius-md); background: var(--dlabsos-panel-bg); }
        .dmo-form-error { margin: 0; font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-danger); }
        .dmo-form-actions { display: flex; justify-content: flex-end; gap: var(--dlabsos-space-2); margin-top: var(--dlabsos-space-1); }
    }
</style>
