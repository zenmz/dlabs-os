<!--
  PinInput — entri PIN/OTP segmented (satu kotak per digit). Membungkus atom
  .dlabsos-input (app.css) per kotak + layout scoped. Auto-advance saat digit
  diketik, backspace mundur & hapus, paste tersebar ke semua kotak, `masked`
  menyembunyikan digit jadi titik. Hanya menerima angka.

  Props: `value` (bind, string angka), `length` (default 4), `masked`,
  `disabled`, `invalid`, `autofocus`, `size` ('sm' | 'md', default 'md').
  Event: `input` (detail=value) tiap perubahan, `complete` (detail=value)
  saat semua kotak terisi. @dlabsos/ui.
-->
<script>
    import { t as tr } from '../../../lib/i18n/index.js';
    import { createEventDispatcher, tick } from 'svelte';
    import { isComposing } from '../../../lib/formKeys.js';

    export let value = '';
    export let length = 4;
    export let masked = false;
    export let disabled = false;
    export let invalid = false;
    export let autofocus = false;
    export let size = 'md'; // 'sm' kotak ringkas (mis. lock screen), 'md' default

    const dispatch = createEventDispatcher();

    let inputs = [];

    // Selalu turunkan tampilan tiap kotak dari `value` (single source of truth) —
    // digit ke-i, atau kosong. Panjang dipotong/di-pad mengikuti `length`.
    $: digits = Array.from({ length }, (_, i) => value[i] ?? '');

    function commit(next) {
        value = next.replace(/\D/g, '').slice(0, length);
        dispatch('input', value);
        if (value.length === length) dispatch('complete', value);
    }

    async function focusBox(index) {
        const clamped = Math.max(0, Math.min(length - 1, index));
        await tick();
        inputs[clamped]?.focus();
        inputs[clamped]?.select();
    }

    // Dipanggil konsumen (mis. lock screen mengembalikan fokus setelah PIN salah).
    export function focus() {
        focusBox(0);
    }

    function onInput(event, index) {
        const raw = event.target.value.replace(/\D/g, '');
        if (!raw) {
            // Field dikosongkan (mis. hapus lewat select+delete) — buang digit di slot ini.
            commit(value.slice(0, index) + value.slice(index + 1));
            return;
        }
        // Ambil digit terakhir yang diketik (kalau user mengetik di atas isi lama).
        const char = raw[raw.length - 1];
        const next = (value.slice(0, index) + char + value.slice(index + 1)).slice(0, length);
        commit(next);
        if (index < length - 1) focusBox(index + 1);
    }

    function onKeydown(event, index) {
        if (event.key === 'Backspace') {
            event.preventDefault();
            if (digits[index]) {
                commit(value.slice(0, index) + value.slice(index + 1));
            } else if (index > 0) {
                commit(value.slice(0, index - 1) + value.slice(index));
                focusBox(index - 1);
            }
        } else if (event.key === 'ArrowLeft') {
            event.preventDefault();
            focusBox(index - 1);
        } else if (event.key === 'ArrowRight') {
            event.preventDefault();
            focusBox(index + 1);
        } else if (event.key === 'Enter' && value.length === length && !isComposing(event)) {
            // `complete` biasanya terkirim otomatis saat digit terakhir diketik.
            // Enter di sini untuk kasus "sudah penuh tapi ditolak": user
            // membetulkan satu digit lalu menekan Enter untuk mencoba lagi.
            // SENGAJA tanpa preventDefault — kalau PinInput berada di dalam
            // <form>, implicit submission-nya tetap harus jalan.
            dispatch('complete', value);
        }
    }

    function onPaste(event, index) {
        event.preventDefault();
        const pasted = (event.clipboardData?.getData('text') ?? '').replace(/\D/g, '');
        if (!pasted) return;
        const next = (value.slice(0, index) + pasted).slice(0, length);
        commit(next);
        focusBox(next.length);
    }
</script>

<div class="dlabsos-pin" class:is-sm={size === 'sm'} class:is-disabled={disabled} role="group" aria-label={$tr('ui.pin.label')}>
    {#each digits as digit, i}
        <input
            bind:this={inputs[i]}
            class="dlabsos-pin-box"
            class:is-invalid={invalid}
            type={masked ? 'password' : 'text'}
            inputmode="numeric"
            autocomplete="off"
            maxlength="1"
            {disabled}
            value={digit}
            aria-label={`Digit ${i + 1}`}
            autofocus={autofocus && i === 0}
            on:input={(e) => onInput(e, i)}
            on:keydown={(e) => onKeydown(e, i)}
            on:paste={(e) => onPaste(e, i)}
            on:focus={(e) => e.target.select()}
        />
    {/each}
</div>

<style>
    @layer dlabsos.components {
    .dlabsos-pin {
        display: inline-flex;
        gap: var(--dlabsos-space-3);
    }

    .dlabsos-pin-box {
        width: 3rem;
        height: 3.4rem;
        padding: 0;
        text-align: center;
        font-size: var(--dlabsos-fs-2xl);
        font-weight: var(--dlabsos-fw-semibold);
        border-radius: var(--dlabsos-radius-md);
    }

    .dlabsos-pin.is-sm {
        gap: var(--dlabsos-space-2);
    }

    .dlabsos-pin.is-sm .dlabsos-pin-box {
        width: 2.3rem;
        height: 2.7rem;
        font-size: var(--dlabsos-fs-lg);
    }

    .dlabsos-pin.is-disabled {
        opacity: 0.5;
    }
    }
</style>
