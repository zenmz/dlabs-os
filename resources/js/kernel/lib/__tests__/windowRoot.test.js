// node --test: leading-element detection for the window top zone.
import { test } from 'node:test';
import assert from 'node:assert/strict';

import { findLeadingWindow } from '../windowRoot.js';

function el(classes = '', children = []) {
    const node = { classList: new Set(classes.split(' ').filter(Boolean)), children: [], parentElement: null };
    node.firstElementChild = null;
    node.closest = (selector) => {
        const cls = selector.replace('.', '');
        for (let n = node; n; n = n.parentElement) if (n.classList.has(cls)) return n;
        return null;
    };
    node.querySelector = () => node.children.find((c) => c.classList.has('dlabsos-window-main')) ?? null;
    for (const child of children) {
        child.parentElement = node;
        node.children.push(child);
    }
    node.firstElementChild = node.children[0] ?? null;
    return node;
}

function windowWith(body) {
    const main = el('dlabsos-window-main', [body]);
    return { win: el('dlabsos-window', [main]), main };
}

test('first-child chain up to the window body is leading', () => {
    const toolbar = el('dlabsos-toolbar');
    const { win } = windowWith(el('desktop-window-body', [el('stack', [toolbar, el('content')])]));
    assert.equal(findLeadingWindow(toolbar), win);
});

test('an element after a sibling is not leading (Toolbar before Split)', () => {
    const sidebar = el('dlabsos-sidebar');
    windowWith(el('desktop-window-body', [el('root', [el('dlabsos-toolbar'), el('dlabsos-split', [sidebar])])]));
    assert.equal(findLeadingWindow(sidebar), null);
});

test('a node outside any window is not leading', () => {
    const lone = el('dlabsos-toolbar');
    el('page', [lone]);
    assert.equal(findLeadingWindow(lone), null);
});

test('an element inside the inspector (not the first child of main) is not leading', () => {
    const inner = el('dlabsos-toolbar');
    const body = el('desktop-window-body', [el('content')]);
    const inspector = el('dlabsos-window-inspector', [inner]);
    const main = el('dlabsos-window-main', [body, inspector]);
    el('dlabsos-window', [main]);
    assert.equal(findLeadingWindow(inner), null);
});
