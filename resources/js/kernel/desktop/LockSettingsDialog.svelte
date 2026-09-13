<!--
  LockSettingsDialog — atur PIN kunci layar (set/ubah/matikan) + idle auto-lock,
  di luar wizard onboarding. Dibuka dari context menu desktop → "Pengaturan PIN…".
  Memakai Modal + PinInput + Select dari @dlabsos/ui; setelah aksi sukses,
  memperbarui store lockStore supaya gerbang render & context menu ikut sinkron.
-->
<script>
    import { Modal, Button, Select, Field, PinInput } from '@dlabsos/ui';
    import { t } from '@dlabsos/i18n';
    import { pinEnabled, idleMinutes, pinLength } from './lockStore.js';

    export let onClose = () => {};

    // PIN baru selalu 6 digit (kuat & konsisten dengan wizard); PIN lama mengikuti
    // panjang yang tersimpan ($pinLength).
    const NEW_LENGTH = 6;

    let current = '';
    let next = '';
    let idle = String($idleMinutes);
    let error = '';
    let busy = false;

    $: idleOptions = [
        { value: '0', label: $t('lockSettings.idle.off') },
        { value: '1', label: $t('lockSettings.idle.min1') },
        { value: '5', label: $t('lockSettings.idle.min5') },
        { value: '10', label: $t('lockSettings.idle.min10') },
        { value: '15', label: $t('lockSettings.idle.min15') },
        { value: '30', label: $t('lockSettings.idle.min30') },
    ];

    async function req(url, method, body) {
        error = '';
        busy = true;
        try {
            const res = await fetch(url, {
                method,
                headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
                body: JSON.stringify(body),
            });
            const data = await res.json().catch(() => ({}));
            if (!res.ok) {
                error = data?.errors?.current?.[0] ?? data?.errors?.pin?.[0] ?? data?.message ?? $t('lockSettings.error.saveFailed');
                return null;
            }
            return data;
        } catch {
            error = $t('lockSettings.error.serverUnreachable');
            return null;
        } finally {
            busy = false;
        }
    }

    async function savePin() {
        if (next.length !== NEW_LENGTH) return;
        const data = await req('/api/lock/pin', 'PUT', { pin: next, current: current || null });
        if (!data) return;
        pinEnabled.set(true);
        pinLength.set(NEW_LENGTH);
        current = '';
        next = '';
        onClose();
    }

    async function disablePin() {
        const data = await req('/api/lock/pin', 'DELETE', { current });
        if (!data) return;
        pinEnabled.set(false);
        current = '';
        onClose();
    }

    async function saveIdle() {
        const data = await req('/api/lock/idle', 'PUT', { idleMinutes: Number(idle) });
        if (!data) return;
        idleMinutes.set(Number(idle));
    }
</script>

<!-- formShell={false}: panel ini memuat DUA aksi mandiri (ganti PIN, simpan
     durasi idle) yang masing-masing pantas punya Enter sendiri. Satu form
     sepanjang panel cuma bisa punya satu tombol default, jadi shell-nya dimatikan
     dan tiap aksi memakai <form> sendiri yang bersaudara (bukan bersarang).
     Tombol "Ubah PIN" duduk di footer, jauh dari field-nya — dihubungkan lewat
     atribut `form` (fitur HTML biasa), bukan dengan memindah DOM. -->
<Modal width="26rem" label={$t('lockSettings.title')} formShell={false} on:backdrop={onClose}>
    <h2 class="lsd-title">{$t('lockSettings.title')}</h2>

    <div class="lsd-fields">
        <form id="lsd-pin-form" on:submit|preventDefault={savePin}>
            {#if $pinEnabled}
                <Field label={$t('lockSettings.currentPin.label')}>
                    <PinInput bind:value={current} length={$pinLength} masked />
                </Field>
                <Field label={$t('lockSettings.newPin.label')}>
                    <PinInput bind:value={next} length={NEW_LENGTH} masked />
                </Field>
            {:else}
                <Field label={$t('lockSettings.setupPin.label')}>
                    <PinInput bind:value={next} length={NEW_LENGTH} masked autofocus />
                </Field>
            {/if}
        </form>

        <form id="lsd-idle-form" on:submit|preventDefault={saveIdle}>
            <Field label={$t('lockSettings.idleField.label')}>
                <div class="lsd-idle">
                    <Select bind:value={idle} options={idleOptions} />
                    <Button type="submit" variant="secondary" size="sm" disabled={busy}>{$t('lockSettings.idleField.save')}</Button>
                </div>
            </Field>
        </form>
    </div>

    {#if error}
        <p class="dlabsos-modal-error">{error}</p>
    {/if}

    <div class="dlabsos-modal-actions">
        {#if $pinEnabled}
            <!-- Mematikan PIN itu aksi destruktif yang tak punya field sendiri —
                 tetap klik sadar, jangan pernah jadi tombol default Enter. -->
            <Button type="button" variant="danger-outline" on:click={disablePin} disabled={busy || current.length < 4}>{$t('lockSettings.disablePin')}</Button>
        {/if}
        <Button type="button" variant="ghost" on:click={onClose}>{$t('lockSettings.close')}</Button>
        <!-- `form="lsd-pin-form"`: tombol ini berada di footer, di LUAR form field
             PIN, jadi ia diikat lewat atribut `form` — dengan begitu Enter di kotak
             PIN memicu tepat tombol ini, bukan "Simpan" milik baris idle. -->
        <Button
            type="submit"
            form="lsd-pin-form"
            variant="primary"
            loading={busy}
            disabled={busy || next.length !== NEW_LENGTH}
        >{$pinEnabled ? $t('lockSettings.submit.change') : $t('lockSettings.submit.activate')}</Button>
    </div>
</Modal>

<style>
    .lsd-title {
        margin: 0 0 var(--dlabsos-space-4);
        font-size: var(--dlabsos-fs-lg);
        font-weight: var(--dlabsos-fw-semibold);
    }

    /* Jarak vertikal antar-Field — .dlabsos-field cuma mengatur gap label→kontrol,
       tak ada spasi antar row, jadi PIN & label idle kepepet tanpa ini. */
    .lsd-fields {
        display: flex;
        flex-direction: column;
        gap: var(--dlabsos-space-5);
        margin-bottom: var(--dlabsos-space-4);
    }

    /* Kedua <form> di dalam .lsd-fields murni pengelompokan SEMANTIK (biar tiap
       aksi punya tombol default Enter sendiri) — `display: contents` menjaga
       anak-anaknya tetap jadi item flex .lsd-fields, jadi jarak antar-Field tak
       berubah. Asosiasi form tak bergantung pada layout, jadi ini aman. */
    .lsd-fields > form {
        display: contents;
    }

    .lsd-idle {
        display: flex;
        gap: var(--dlabsos-space-3);
        align-items: center;
    }
</style>
