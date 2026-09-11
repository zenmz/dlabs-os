// Svelte action buat bikin modal dialog plugin bisa di-drag ke mana saja —
// dipakai lintas plugin (dtabula/dwebenv dsb) lewat import relatif ke
// '../../kernel/components/draggableDialog.js', konsisten dengan pola themeStore.js
// (lihat docs/00-reference/50-workspace/00-desktop-kernel.md): file di resources/js/kernel/
// dianggap selalu ada di instalasi manapun, aman diimpor plugin meski plugin
// itu sendiri di-export/import terpisah.
//
// Tampilan awal dialog tetap di tengah (di-render lewat flex centering di
// overlay-nya seperti biasa) — drag baru "mengunci" posisi ke fixed left/top
// begitu user mulai menggeser, jadi transisinya mulus dari posisi tengah,
// bukan lompat.
export function draggableDialog(node) {
    let dragging = false;
    let startX = 0;
    let startY = 0;
    let originX = 0;
    let originY = 0;

    function onPointerDown(event) {
        // Jangan mulai drag kalau klik kena elemen interaktif (tombol, input,
        // dsb) di dalam dialog — biar form/tombol di dalamnya tetap normal.
        if (event.target.closest('button, input, select, textarea, a, label')) return;

        dragging = true;
        startX = event.clientX;
        startY = event.clientY;

        const rect = node.getBoundingClientRect();
        originX = rect.left;
        originY = rect.top;

        node.style.position = 'fixed';
        node.style.left = `${originX}px`;
        node.style.top = `${originY}px`;
        node.style.margin = '0';

        window.addEventListener('pointermove', onPointerMove);
        window.addEventListener('pointerup', onPointerUp, { once: true });
    }

    function onPointerMove(event) {
        if (!dragging) return;
        node.style.left = `${originX + (event.clientX - startX)}px`;
        node.style.top = `${originY + (event.clientY - startY)}px`;
    }

    function onPointerUp() {
        dragging = false;
        window.removeEventListener('pointermove', onPointerMove);
    }

    node.classList.add('dlabsos-draggable-dialog');
    node.addEventListener('pointerdown', onPointerDown);

    return {
        destroy() {
            node.removeEventListener('pointerdown', onPointerDown);
            window.removeEventListener('pointermove', onPointerMove);
        },
    };
}
