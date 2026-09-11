<!--
  StepPassphrase — wizard "Ajukan" langkah 3: passphrase key pemegang cert
  (punya pemohon sendiri, BUKAN root) + ringkasan sebelum submit.
  Meter kekuatan murni panjang karakter (bukan penilaian kompleksitas
  kriptografis) — cuma umpan balik cepat, validasi sebenarnya tetap di
  RequestForm.svelte (min. 14) & server.

  Ringkasan field spesifik tipe dirender GENERIK dari `summary.certFields`:
  sejak wizard melayani 3 cert type, `capabilities` tak ada untuk 2 di
  antaranya — `.join()` di atasnya bukan pesan error, tapi crash render.
-->
<script>
    import { Input, Field } from '@dlabsos/ui';

    export let passphrase;
    export let passphraseConfirm;
    export let summary; // { certType, certId, holderLabel, productScope, certFields, fromDate, toDate, neverExpires }

    $: strength = Math.min(1, passphrase.length / 24);

    function ringkasNilai(value) {
        if (Array.isArray(value)) return value.length ? value.join(', ') : '—';
        if (value === null || value === undefined || value === '') return '—';
        return String(value);
    }

    $: certFieldEntries = Object.entries(summary.certFields ?? {});
</script>

<p class="dmo-hint-block">
    Membungkus key BARU milikmu sendiri, terikat ke mesin ini (Argon2id + XChaCha20-Poly1305).
    Root Council TIDAK butuh passphrase ini.
</p>

<div class="dmo-row">
    <Field label="passphrase (min. 14)" forId="dmo-pass">
        <Input id="dmo-pass" type="password" bind:value={passphrase} />
    </Field>
    <Field label="konfirmasi" forId="dmo-pass-confirm">
        <Input id="dmo-pass-confirm" type="password" bind:value={passphraseConfirm} />
    </Field>
</div>
{#if passphrase}
    <div class="dmo-strength">
        <div class="dmo-strength-bar"><span style="width:{strength * 100}%"></span></div>
        <span class="dmo-hint">{passphrase.length} karakter</span>
    </div>
{/if}

<div class="dmo-summary">
    <div class="dmo-summary-title">Ringkasan</div>
    <div>
        <strong>{summary.certId || '(cert_id belum diisi)'}</strong>
        <span class="dmo-hint"> · {summary.certType}</span>
        {#if summary.holderLabel}<span class="dmo-hint"> · {summary.holderLabel}</span>{/if}
    </div>
    <div class="dmo-hint">scope {summary.productScope || '*'}</div>
    {#each certFieldEntries as [key, value] (key)}
        <div class="dmo-hint">{key}: {ringkasNilai(value)}</div>
    {/each}
    <div class="dmo-hint">
        berlaku {summary.neverExpires ? 'tidak pernah kedaluwarsa' : `${summary.fromDate} — ${summary.toDate}`}
    </div>
</div>

<style>
    @layer dlabsos.components {
        .dmo-row { display: flex; align-items: end; gap: var(--dlabsos-space-3); flex-wrap: wrap; }
        .dmo-hint-block { margin: 0; color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-sm); }
        .dmo-hint { color: var(--dlabsos-text-muted); font-size: var(--dlabsos-fs-xs); }
        .dmo-strength { display: flex; align-items: center; gap: var(--dlabsos-space-2); }
        .dmo-strength-bar { flex: 1; max-width: 12rem; height: 0.35rem; border-radius: var(--dlabsos-radius-full); background: var(--dlabsos-surface-hover); overflow: hidden; }
        .dmo-strength-bar span { display: block; height: 100%; background: var(--dlabsos-blue); transition: width 0.15s ease; }
        .dmo-summary { display: flex; flex-direction: column; gap: var(--dlabsos-space-1); padding: var(--dlabsos-space-3); border: 1px solid var(--dlabsos-panel-border); border-radius: var(--dlabsos-radius-md); background: var(--dlabsos-panel-bg-muted); font-size: var(--dlabsos-fs-sm); }
        .dmo-summary-title { font-size: var(--dlabsos-fs-xs); color: var(--dlabsos-text-muted); text-transform: uppercase; letter-spacing: 0.03em; }
    }
</style>
