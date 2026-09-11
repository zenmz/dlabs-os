// Katalog kategori "Kernel" — surface yang DISEDIAKAN kernel, BUKAN komponen
// fondasi yang di-import. Didokumentasikan di galeri supaya jelas cara pakainya;
// preview-nya berupa tombol pemicu yang memanggil ctx.ui.* (bukan komponen live).
// component: null + demo menandai PreviewPanel untuk render pemicu.
export default [
    {
        id: 'dialog',
        name: 'Dialog',
        category: 'kernel',
        layer: 'kernel',
        description: 'Modal milik core. JANGAN bikin overlay sendiri — panggil ctx.ui.dialog({ title, component, props, actions, chrome }). Backdrop, drag, z-index, & lifecycle diurus DialogHost.',
        backedBy: ['ctx.ui.dialog()', 'kernel/desktop/DialogHost.svelte', '.dlabsos-modal-actions'],
        component: null,
        demo: 'dialog',
        variants: [],
        props: [
            { name: 'title', type: 'string', default: '—' },
            { name: 'component', type: 'Svelte component', default: '—' },
            { name: 'props', type: 'object', default: '{}' },
            { name: 'actions', type: 'Array<{label,variant,onClick}>', default: '[]' },
            { name: 'chrome', type: 'boolean', default: 'true' },
        ],
    },
    {
        id: 'toast',
        name: 'Toast',
        category: 'kernel',
        layer: 'kernel',
        description: 'Notifikasi transien global milik core (auto-dismiss). Panggil ctx.ui.toast({ message, variant, title, duration }) atau ctx.ui.toast("pesan"). Ditampilkan ToastHost (dirender sekali oleh Desktop). Global, bukan per-window.',
        backedBy: ['ctx.ui.toast()', 'kernel/desktop/ToastHost.svelte', 'kernel/desktop/toastStore.js'],
        component: null,
        demo: 'toast',
        variants: [],
        props: [
            { name: 'message', type: 'string', default: '—' },
            { name: 'variant', type: "'info'|'success'|'warn'|'danger'", default: "'info'" },
            { name: 'title', type: 'string', default: "''" },
            { name: 'duration', type: 'number (ms, 0=sticky)', default: '3200' },
        ],
    },
    {
        id: 'confirm',
        name: 'Confirm',
        category: 'kernel',
        layer: 'kernel',
        description: 'Konfirmasi milik core. Panggil ctx.ui.confirm({ message, confirmLabel, confirmWord }) → resolve boolean. confirmWord memaksa user mengetik kata (mis. slug) untuk aksi destruktif.',
        backedBy: ['ctx.ui.confirm()', 'kernel/desktop/dialogStore.js'],
        component: null,
        demo: 'confirm',
        variants: [],
        props: [
            { name: 'message', type: 'string', default: '—' },
            { name: 'confirmLabel', type: 'string', default: "'OK'" },
            { name: 'confirmWord', type: 'string', default: 'undefined' },
        ],
    },
    {
        id: 'contextmenu',
        name: 'ContextMenu',
        category: 'kernel',
        layer: 'kernel',
        description: 'Menu klik-kanan milik chrome desktop (kernel/desktop/ContextMenu.svelte). Untuk menu di dalam plugin, pakai primitive <Menu> (kategori Layout).',
        backedBy: ['kernel/desktop/ContextMenu.svelte'],
        component: null,
        demo: null,
        variants: [],
        props: [],
    },
];
