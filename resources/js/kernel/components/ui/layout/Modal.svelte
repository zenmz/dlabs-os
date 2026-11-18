<!--
  Modal — shell overlay + panel terpusat untuk dialog inti. Menyediakan backdrop
  (klik-luar → event `backdrop`), panel bertoken, drag (draggableDialog), dan
  SEMANTIK FORM (lihat blok besar di bawah) — supaya presenter (DialogHost) &
  overlay lain tak lagi menulis ulang position:fixed/inset/centering/backdrop
  maupun penanganan keyboard sendiri. Isi lewat <slot />.

  Props: `width` (CSS width panel, mis. '24rem'), `wide` (preset lebar),
  `bare` (chrome:false — panel transparan, konten atur bingkainya sendiri),
  `zIndex`, `label` (aria), `draggable` (default true), `formShell`
  (default: true kecuali `bare`), `dismissible` (Escape/backdrop menutup,
  default true), `autofocus` (default true). @dlabsos/ui.

  CATATAN untuk konsumen: Modal MENG-KLIK tombol default sendiri saat Enter
  (meniru implicit submission). Jadi jangan memasang `on:submit` sebagai jalur
  aksi kedua di samping `on:click` tombol submit — aksinya akan jalan dua kali.
  `on:submit` di sini murni sinyal, dan default browser-nya sudah dicegah.
-->
<script context="module">
    // Tumpukan dialog yang sedang hidup, urut waktu mount. Hanya yang PALING ATAS
    // yang menangani keyboard — tanpa ini, dialog di bawahnya ikut bereaksi pada
    // Escape/Tab/Enter yang sama.
    const stack = [];
</script>

<script>
    import { createEventDispatcher, onDestroy, onMount, tick } from 'svelte';
    import { draggableDialog } from '../../draggableDialog.js';
    import { isCommandEnter, isEnterSubmit, isMultilineTarget } from '../../../lib/formKeys.js';

    export let width = undefined;
    export let size = null; // null | 'sm' | 'md' | 'lg' | 'xl' | 'full'
    export let wide = false;
    export let bare = false;
    export let zIndex = 2000;
    export let label = undefined;
    export let draggable = true;
    // `shadow=false` mematikan bayangan wrapper — untuk panel `bare` yang sudah
    // membawa shadow-nya sendiri (mis. ThemeDialog/BackgroundPicker) supaya tak dobel.
    export let shadow = true;

    // PANEL DIRENDER SEBAGAI <form>. Ini inti "dialog berperilaku seperti form":
    // begitu isinya berada di dalam <form> dan tombol utamanya `type="submit"`,
    // IMPLICIT SUBMISSION browser yang bekerja — Enter di input satu baris
    // meng-klik tombol default, Enter di <textarea> tetap newline, dan tombol
    // yang `disabled` (validasi belum lolos) otomatis memblokir submit.
    //
    // Default `null` = ikut `!bare`: dialog `bare` merender chrome-nya sendiri
    // dan sebagian sudah punya <form> sendiri (BackgroundPickerDialog) — form
    // bersarang itu HTML tak sah, jadi jangan dibungkus dua kali. Panel `bare`
    // TETAP dapat Enter lewat jalur fallback di `onKeydown` (lihat di sana),
    // jadi janji "Enter men-submit" berlaku untuk SEMUA dialog, bukan cuma yang
    // ber-chrome.
    export let formShell = null;
    // Escape & klik backdrop menutup dialog. Matikan untuk dialog yang tak boleh
    // ditinggalkan setengah jalan.
    export let dismissible = true;
    // Fokus otomatis ke field pertama saat dialog muncul. Tanpa ini fokus
    // tertinggal di window DI BELAKANG dialog dan Enter tak pernah sampai.
    export let autofocus = true;

    const dispatch = createEventDispatcher();

    $: asForm = formShell ?? !bare;

    let panel;
    let previouslyFocused = null;
    const self = {};

    const FOCUSABLE =
        'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), ' +
        'select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

    const isTopmost = () => stack[stack.length - 1] === self;

    function focusables() {
        if (!panel) return [];
        // getClientRects() menyaring elemen yang tersembunyi (display:none / di
        // dalam cabang {#if} yang belum terlihat) tanpa memaksa layout penuh.
        return Array.from(panel.querySelectorAll(FOCUSABLE)).filter((el) => el.getClientRects().length > 0);
    }

    /**
     * Tombol default panel ini — submit PERTAMA dalam urutan DOM, persis aturan
     * HTML. Kalau tombol itu `disabled`, jawabannya "tidak ada tombol default",
     * BUKAN "pakai submit berikutnya": melompat ke tombol berikutnya pernah
     * membuat Cmd+Enter mengeksekusi aksi danger saat tombol primary-nya masih
     * terkunci validasi.
     */
    function defaultButton() {
        const btn = panel?.querySelector('button[type="submit"], input[type="submit"]');
        return btn && !btn.disabled ? btn : null;
    }

    /**
     * Emulasi implicit submission: spesifikasi HTML bilang "klik tombol default",
     * bukan "kirim event submit". Bedanya penting — body dialog milik plugin
     * memasang logikanya di `on:click` tombol, jadi requestSubmit() akan
     * melewatkan mereka.
     */
    function clickDefaultButton() {
        const btn = defaultButton();
        if (!btn) return false;
        btn.click();
        return true;
    }

    /**
     * Apakah ada lapisan floating bits-ui (dropdown Select/Combobox, Popover,
     * Tooltip, menu) yang sedang terbuka DI DALAM panel ini.
     *
     * Perlu dicek karena bits-ui memasang handler Escape-nya di DOCUMENT dan
     * mendaftarkannya belakangan — tanpa pengecekan ini, Escape yang dimaksudkan
     * untuk menutup dropdown malah menutup seluruh dialog. Registry
     * `bitsEscapeLayers` milik bits-ui hanya berisi lapisan yang sedang aktif.
     *
     * Node layer-nya dicek harus berada di dalam panel: cek global belaka bikin
     * Escape mati total selama pointer cuma menggantung di sebuah Tooltip —
     * Tooltip pun mendaftar sebagai layer.
     */
    function floatingLayerInPanel() {
        const layers = globalThis.bitsEscapeLayers;
        if (!layers?.size || !panel) return false;
        for (const layer of layers.keys()) {
            const node = layer?.opts?.ref?.current;
            // Layer tanpa node yang bisa dilacak: anggap relevan (konservatif —
            // lebih baik Escape butuh dua kali tekan daripada menutup dialog
            // yang sedang dipakai).
            if (!node || panel.contains(node) || node.contains?.(panel)) return true;
        }
        return false;
    }

    function onKeydown(event) {
        if (!isTopmost()) return;

        // Auto-repeat menahan Enter/Spasi pada tombol yang SEDANG ter-fokus.
        // Skenario nyata: user menahan Enter untuk men-submit form, dialog
        // konfirmasi muncul dengan tombolnya ter-fokus, dan repeat yang masih
        // berjalan langsung mengeksekusi aksi destruktif sebelum sempat dibaca.
        if (event.repeat && (event.key === 'Enter' || event.key === ' ') && document.activeElement?.tagName === 'BUTTON') {
            event.preventDefault();
            return;
        }

        if (event.key === 'Escape') {
            if (event.defaultPrevented) return;
            // Escape pertama milik dropdown yang terbuka; dialog baru berikutnya.
            // Tetap ditahan supaya tak menembus ke Desktop.svelte.
            if (floatingLayerInPanel()) {
                event.stopPropagation();
                return;
            }
            // WAJIB ditahan juga saat dialog TIDAK dismissible: kalau dibiarkan
            // lewat, Escape ditangkap Desktop.svelte dan KELUAR DARI SPACE —
            // dialog yang sengaja tak boleh ditinggalkan malah jadi jalan pintas.
            event.preventDefault();
            event.stopPropagation();
            if (dismissible) dispatch('backdrop');
            return;
        }

        // Cmd+Enter (macOS) / Ctrl+Enter (Windows/Linux) — satu-satunya jalur
        // submit dari dalam <textarea>, tempat Enter polos wajib jadi newline.
        if (isCommandEnter(event)) {
            if (event.defaultPrevented) return;
            if (clickDefaultButton()) {
                event.preventDefault();
                event.stopPropagation();
            }
            return;
        }

        if (event.key === 'Tab') {
            trapTab(event);
            return;
        }

        // Jaring pengaman Enter untuk dua kasus yang TIDAK dicakup implicit
        // submission native:
        //   1. panel `bare`/`chrome:false` — panelnya `<div>`, tak ada form;
        //   2. dialog di dalam dialog — panel dalam yang bukan form membuat
        //      input-nya, secara DOM, milik form dialog LUAR; tanpa ini Enter
        //      men-submit dialog induk, bukan yang sedang dilihat user.
        //
        // Syaratnya: form pemilik target harus berada DI DALAM panel ini. Itu
        // benar untuk panel-yang-sekaligus-form (`contains` mencakup dirinya
        // sendiri) MAUPUN untuk panel `formShell={false}` yang memuat beberapa
        // <form> bersaudara — di situ native justru lebih tepat dari kita,
        // karena ia tahu tombol default milik form yang MANA.
        if (isEnterSubmit(event) && !event.defaultPrevented && !isMultilineTarget(event)) {
            const el = event.target;
            if (!(el instanceof Element) || !panel?.contains(el)) return;
            if (el.form && panel.contains(el.form)) return;
            if (el.tagName === 'BUTTON' || el.tagName === 'A') return;
            if (clickDefaultButton()) {
                event.preventDefault();
                event.stopPropagation();
            }
        }
    }

    // Tab tak boleh berjalan ke elemen di window di belakang dialog.
    function trapTab(event) {
        const items = focusables();
        if (items.length === 0) return;
        const first = items[0];
        const last = items[items.length - 1];
        const active = document.activeElement;
        const outside = !panel.contains(active);

        if (event.shiftKey && (active === first || outside)) {
            event.preventDefault();
            last.focus();
        } else if (!event.shiftKey && (active === last || outside)) {
            event.preventDefault();
            first.focus();
        }
    }

    const canFocus = (el) => el instanceof HTMLElement && el.matches(FOCUSABLE) && el.getClientRects().length > 0;

    async function focusInitial() {
        await tick();
        if (!panel) return;

        // `[data-autofocus]` boleh menempel di pembungkus yang tak fokusabel —
        // kalau begitu ia diabaikan, bukan bikin fokus hilang diam-diam.
        const explicit = panel.querySelector('[data-autofocus]');
        const field = canFocus(explicit)
            ? explicit
            : panel.querySelector(
                  'input:not([disabled]):not([type="hidden"]):not([type="checkbox"]):not([type="radio"]), ' +
                      'textarea:not([disabled]), select:not([disabled])'
              );
        // Tanpa field, fokus jatuh ke PANEL — bukan ke tombol default. Kalau
        // tombol yang difokuskan, dialog konfirmasi polos ("Hapus project?")
        // datang dengan tombol destruktifnya terkokang di bawah Enter DAN Spasi.
        // Enter tetap mengonfirmasi lewat jaring pengaman di onKeydown (target =
        // panel), jadi yang hilang hanya jalur Spasi. Ini juga pola yang
        // dianjurkan WAI-ARIA APG untuk alert dialog.
        const target = field ?? panel;
        if (!target) return;

        target.focus?.({ preventScroll: true });
        // Opt-in: `data-autofocus="select"` untuk dialog rename, tempat mengganti
        // seluruh isi memang yang diinginkan. Default tidak menyeleksi supaya
        // form sunting tak kehilangan isinya begitu user mengetik satu huruf.
        if (explicit?.dataset?.autofocus === 'select') target.select?.();
    }

    onMount(() => {
        previouslyFocused = document.activeElement;
        stack.push(self);
        // Listener di DOCUMENT, bukan di panel: panel sendiri tak fokusabel, jadi
        // sekali user meng-klik area padding/judul, `activeElement` pindah ke
        // <body> dan handler yang menempel di panel tak pernah menyala lagi —
        // Escape lalu menembus ke Desktop.svelte dan keluar dari Space.
        document.addEventListener('keydown', onKeydown);
        if (autofocus) focusInitial();
    });

    onDestroy(() => {
        document.removeEventListener('keydown', onKeydown);
        const wasTopmost = isTopmost();
        const i = stack.indexOf(self);
        if (i !== -1) stack.splice(i, 1);
        // Kembalikan fokus ke pemicunya — hanya kalau dialog ini yang teratas
        // (kalau tidak, kita merebut fokus dari dialog yang masih terbuka di
        // atasnya), dan hanya kalau elemennya tidak ikut hilang bersama window
        // yang ditutup.
        if (wasTopmost && previouslyFocused?.isConnected) previouslyFocused.focus?.({ preventScroll: true });
    });

    // Bungkus draggableDialog jadi opsional tanpa `use:` bercabang (Svelte tak
    // bisa apply action secara kondisional inline). `update` menangani kasus
    // `draggable` berubah reaktif (attach/detach ulang).
    function drag(node, enabled) {
        let handle = enabled ? draggableDialog(node) : null;
        return {
            update(next) {
                if (next === enabled) return;
                enabled = next;
                handle?.destroy?.();
                handle = next ? draggableDialog(node) : null;
            },
            destroy() { handle?.destroy?.(); },
        };
    }
</script>

<div
    class="dlabsos-overlay"
    role="presentation"
    style:z-index={zIndex}
    on:pointerdown|self={() => dismissible && dispatch('backdrop')}
>
    <svelte:element
        this={asForm ? 'form' : 'div'}
        bind:this={panel}
        class="dlabsos-modal"
        class:dlabsos-modal-sm={size === 'sm'}
        class:dlabsos-modal-md={size === 'md'}
        class:dlabsos-modal-lg={size === 'lg'}
        class:dlabsos-modal-xl={size === 'xl'}
        class:dlabsos-modal-full={size === 'full'}
        class:dlabsos-modal-wide={wide}
        class:dlabsos-modal-bare={bare}
        style:width={width ?? null}
        style:box-shadow={shadow ? null : 'none'}
        use:drag={draggable}
        role="dialog"
        aria-modal="true"
        aria-label={label}
        tabindex="-1"
        on:submit|preventDefault={(e) => dispatch('submit', e)}
    >
        <slot />
    </svelte:element>
</div>

<style>
    @layer dlabsos.components {
        .dlabsos-overlay {
            position: fixed;
            inset: 0;
            display: flex;
            align-items: center;
            justify-content: center;
            background: var(--dlabsos-overlay-backdrop);
        }

        .dlabsos-modal {
            width: 26rem;
            max-width: calc(100vw - 2rem);
            max-height: 85vh;
            display: flex;
            flex-direction: column;
            min-width: 0;
            overflow-x: hidden;
            overflow-y: auto;
            box-sizing: border-box;
            /* Panel bisa berupa <form>; sebagian UA stylesheet memberi form
               margin bawaan. Nol-kan supaya tak menggeser posisi tengah. */
            margin: 0;
            background: var(--dlabsos-panel-bg);
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-lg);
            padding: var(--dlabsos-space-5);
            box-shadow: var(--dlabsos-shadow-lg);
            font-size: var(--dlabsos-fs-md);
            color: var(--dlabsos-text);
        }

        /* Panel fokusabel secara programatik (tabindex -1) tapi jangan
           menampilkan cincin fokus seperti kontrol form. */
        .dlabsos-modal:focus {
            outline: none;
        }

        .dlabsos-modal-sm {
            width: 22rem;
        }

        .dlabsos-modal-md {
            width: 26rem;
        }

        .dlabsos-modal-lg,
        .dlabsos-modal-wide {
            width: min(52rem, calc(100vw - 3rem));
        }

        .dlabsos-modal-xl {
            width: min(68rem, calc(100vw - 3rem));
        }

        .dlabsos-modal-full {
            width: calc(100vw - 3rem);
            height: calc(100vh - 3rem);
            max-height: calc(100vh - 3rem);
        }

        /* Dialog yang render chrome-nya sendiri (chrome:false, mis. RawConfigEditorDialog,
           panel Nginx/Supervisor) — wrapper core jangan ikut memaksakan lebar/padding/bingkai.
           Biar komponen di dalam yang menentukan lebar & tampilannya sendiri. */
        .dlabsos-modal-bare {
            width: auto;
            padding: 0;
            background: transparent;
            border: none;
            border-radius: var(--dlabsos-radius-lg);
            /* box-shadow SENGAJA tidak di-reset — bare panel tetap mewarisi shadow
               dari .dlabsos-modal (perilaku lama dipertahankan). */
        }
    }
</style>
