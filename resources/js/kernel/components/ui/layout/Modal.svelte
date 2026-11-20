<!--
  Modal — shared overlay + panel shell for core dialogs. Provides the backdrop
  (outside click → `backdrop` event), a tokenised panel, drag (draggableDialog) and
  form semantics. Content goes in <slot />.

  Props: `width`, `wide`, `bare` (chrome:false — transparent panel), `zIndex`,
  `label` (aria), `draggable` (default true), `formShell` (default: true unless
  `bare`), `dismissible` (Escape/backdrop closes, default true), `autofocus`
  (default true). @dlabsos/ui.

  Modal clicks the default button itself on Enter (mimicking implicit submission),
  so do not wire `on:submit` as a second action path next to the submit button's
  `on:click` — the action would run twice. `on:submit` is only a signal here.
-->
<script context="module">
    // Live dialogs in mount order; only the topmost handles the keyboard.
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
    // `shadow=false` drops the wrapper shadow, for `bare` panels that carry their own.
    export let shadow = true;

    // Panel renders as a <form> so the browser's implicit submission works: Enter in a
    // single-line input clicks the default button, Enter in a <textarea> stays a newline,
    // and a `disabled` default button blocks submit. Default `null` follows `!bare`:
    // `bare` dialogs may already contain their own <form> (nested forms are invalid) and
    // still get Enter through the fallback in `onKeydown`.
    export let formShell = null;
    // Escape and backdrop click close the dialog; disable for dialogs that must not be abandoned.
    export let dismissible = true;
    // Focus the first field on open; otherwise focus stays in the window behind and Enter never arrives.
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
        // getClientRects() filters hidden elements without forcing a full layout.
        return Array.from(panel.querySelectorAll(FOCUSABLE)).filter((el) => el.getClientRects().length > 0);
    }

    /** The panel's default button: the FIRST submit in DOM order. If it is `disabled` there is no default; never fall through to the next submit. */
    function defaultButton() {
        const btn = panel?.querySelector('button[type="submit"], input[type="submit"]');
        return btn && !btn.disabled ? btn : null;
    }

    /** Implicit submission emulation: click the default button, not requestSubmit(), so handlers on the button's `on:click` still run. */
    function clickDefaultButton() {
        const btn = defaultButton();
        if (!btn) return false;
        btn.click();
        return true;
    }

    /**
     * Whether a floating bits-ui layer (Select/Combobox, Popover, Tooltip, menu) is open INSIDE this panel.
     * bits-ui registers its Escape handler on DOCUMENT later than ours, so without this check Escape meant
     * for a dropdown closes the dialog; the layer node must be inside the panel or a hovered Tooltip would block Escape.
     */
    function floatingLayerInPanel() {
        const layers = globalThis.bitsEscapeLayers;
        if (!layers?.size || !panel) return false;
        for (const layer of layers.keys()) {
            const node = layer?.opts?.ref?.current;
            // Untraceable layer: assume relevant (better two Escapes than closing a dialog in use).
            if (!node || panel.contains(node) || node.contains?.(panel)) return true;
        }
        return false;
    }

    function onKeydown(event) {
        if (!isTopmost()) return;

        // Swallow auto-repeat on the focused button so a held Enter cannot trigger a destructive action unseen.
        if (event.repeat && (event.key === 'Enter' || event.key === ' ') && document.activeElement?.tagName === 'BUTTON') {
            event.preventDefault();
            return;
        }

        if (event.key === 'Escape') {
            if (event.defaultPrevented) return;
            // First Escape belongs to the open dropdown; still stopped so it does not reach Desktop.svelte.
            if (floatingLayerInPanel()) {
                event.stopPropagation();
                return;
            }
            // Must also be stopped when not dismissible, or Escape reaches Desktop.svelte and leaves the Space.
            event.preventDefault();
            event.stopPropagation();
            if (dismissible) dispatch('backdrop');
            return;
        }

        // Cmd/Ctrl+Enter: the only submit path from a <textarea>, where plain Enter is a newline.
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

        // Enter safety net where native implicit submission does not apply: `bare` panels (no form)
        // and nested dialogs (the input belongs to the OUTER form in the DOM). The target's form must
        // be inside this panel; sibling <form>s in `formShell={false}` panels are left to native.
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

    // Tab must not reach elements in windows behind the dialog.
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

        // `[data-autofocus]` on a non-focusable wrapper is ignored rather than losing focus.
        const explicit = panel.querySelector('[data-autofocus]');
        const field = canFocus(explicit)
            ? explicit
            : panel.querySelector(
                  'input:not([disabled]):not([type="hidden"]):not([type="checkbox"]):not([type="radio"]), ' +
                      'textarea:not([disabled]), select:not([disabled])'
              );
        // Without a field focus lands on the PANEL, not the default button, so a plain confirm
        // dialog does not arrive with its destructive button armed under Enter AND Space (WAI-ARIA APG).
        const target = field ?? panel;
        if (!target) return;

        target.focus?.({ preventScroll: true });
        // Opt-in `data-autofocus="select"` selects the content (e.g. rename dialogs).
        if (explicit?.dataset?.autofocus === 'select') target.select?.();
    }

    onMount(() => {
        previouslyFocused = document.activeElement;
        stack.push(self);
        // Listener on DOCUMENT: the panel is not focusable, so after a click on padding/title
        // activeElement moves to <body> and a panel handler would never fire again.
        document.addEventListener('keydown', onKeydown);
        if (autofocus) focusInitial();
    });

    onDestroy(() => {
        document.removeEventListener('keydown', onKeydown);
        const wasTopmost = isTopmost();
        const i = stack.indexOf(self);
        if (i !== -1) stack.splice(i, 1);
        // Restore focus to the trigger only if this dialog is topmost and the element still exists.
        if (wasTopmost && previouslyFocused?.isConnected) previouslyFocused.focus?.({ preventScroll: true });
    });

    // Optional draggableDialog without a conditional `use:`; `update` handles a reactive `draggable` change.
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
            /* Some UA stylesheets give forms a default margin; zero it so centring holds. */
            margin: 0;
            background: var(--dlabsos-panel-bg);
            border: 1px solid var(--dlabsos-panel-border);
            border-radius: var(--dlabsos-radius-lg);
            padding: var(--dlabsos-space-5);
            box-shadow: var(--dlabsos-shadow-lg);
            font-size: var(--dlabsos-fs-md);
            color: var(--dlabsos-text);
        }

        /* Programmatically focusable (tabindex -1) but no focus ring. */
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

        /* Dialogs rendering their own chrome (chrome:false): the core wrapper must not force width/padding/frame. */
        .dlabsos-modal-bare {
            width: auto;
            padding: 0;
            background: transparent;
            border: none;
            border-radius: var(--dlabsos-radius-lg);
            /* box-shadow deliberately not reset: bare panels inherit it from .dlabsos-modal. */
        }
    }
</style>
