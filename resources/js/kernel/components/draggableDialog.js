// Svelte action making plugin modal dialogs draggable; starts centered, then locks to fixed left/top on first drag.
export function draggableDialog(node) {
    let dragging = false;
    let startX = 0;
    let startY = 0;
    let originX = 0;
    let originY = 0;

    function onPointerDown(event) {
        // Ignore drags starting on interactive elements inside the dialog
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
