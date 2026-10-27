// Runner: `node --test`. Siklus jendela ADR-124 P1–P2, dibaca dari AST karena modulnya tak bisa di-import di luar Vite (echo.js, import.meta.glob).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { parse } from 'svelte/compiler';

const KERNEL = path.resolve(fileURLToPath(new URL('.', import.meta.url)), '..', 'kernel', 'desktop');

function program(file) {
    const source = fs.readFileSync(path.join(KERNEL, file), 'utf8');
    const ast = file.endsWith('.svelte')
        ? parse(source, { modern: true })
        : parse(`<script>${source}</script>`, { modern: true });
    return ast.instance.content;
}

function* walk(node) {
    if (!node || typeof node !== 'object') return;
    if (typeof node.type === 'string') yield node;
    for (const [key, value] of Object.entries(node)) {
        if (key === 'parent') continue;
        if (Array.isArray(value)) for (const child of value) yield* walk(child);
        else if (value && typeof value === 'object') yield* walk(value);
    }
}

function calls(node, predicate) {
    return [...walk(node)].filter((n) => n.type === 'CallExpression' && predicate(n));
}

const memberCall = (object, property) => (n) =>
    n.callee.type === 'MemberExpression' && n.callee.object.name === object && n.callee.property.name === property;

test('P1: Window.svelte membongkar plugin dengan container yang di-mount-nya', () => {
    const ast = program('Window.svelte');
    const [unmount] = calls(ast, memberCall('pluginModule', 'unmount'));
    assert.ok(unmount, 'pluginModule.unmount(...) tak ditemukan');
    assert.equal(unmount.arguments.length, 1);
    const container = unmount.arguments[0].name;

    const [mount] = calls(ast, memberCall('pluginModule', 'mount'));
    const mounted = mount.arguments[0].name;
    const assigned = [...walk(ast)].some((n) => n.type === 'AssignmentExpression'
        && n.left.name === container && n.right.name === mounted);
    assert.ok(assigned, `${container} tak diisi elemen yang sama dengan mount(${mounted})`);
});

test('P2: ctx.window.close() dari chromeFor menutup window miliknya', () => {
    const ast = program('windowChromeStore.js');
    const chromeFor = [...walk(ast)].find((n) => n.type === 'FunctionDeclaration' && n.id?.name === 'chromeFor');
    const param = chromeFor.params[0].name;
    const returned = [...walk(chromeFor.body)].find((n) => n.type === 'ReturnStatement').argument;
    const close = returned.properties.find((p) => p.key?.name === 'close');
    assert.ok(close, 'chromeFor() tak punya close');

    const [call] = calls(close, (n) => n.callee.name === 'closeWindow');
    assert.ok(call, 'close() tak memanggil closeWindow');
    assert.deepEqual(call.arguments.map((a) => a.name), [param]);
});

test('P2: window surface widget mendapat chrome yang sama', () => {
    const ast = program('widgetContext.js');
    assert.equal(calls(ast, (n) => n.callee.name === 'chromeFor').length, 1);
});

test('P2: ctx.window.setArgs() mengganti args window miliknya tanpa fokus dan tanpa onArgs', () => {
    const chrome = program('windowChromeStore.js');
    const chromeFor = [...walk(chrome)].find((n) => n.type === 'FunctionDeclaration' && n.id?.name === 'chromeFor');
    const param = chromeFor.params[0].name;
    const returned = [...walk(chromeFor.body)].find((n) => n.type === 'ReturnStatement').argument;
    const setArgs = returned.properties.find((p) => p.key?.name === 'setArgs');
    assert.ok(setArgs, 'chromeFor() tak punya setArgs');
    const [call] = calls(setArgs, (n) => n.callee.name === 'setWindowArgs');
    assert.equal(call?.arguments[0].name, param);

    const store = program('windowStore.js');
    const fn = [...walk(store)].find((n) => n.type === 'FunctionDeclaration' && n.id?.name === 'setWindowArgs');
    assert.ok(fn, 'windowStore.setWindowArgs tak ditemukan');
    const [first] = fn.body.body;
    assert.equal(first.type, 'IfStatement', 'setWindowArgs wajib memeriksa window ada sebelum apa pun');
    assert.equal(first.consequent.type, 'ReturnStatement');
    assert.equal(first.consequent.argument.value, false);
    assert.ok(calls(first.test, (n) => n.callee.type === 'MemberExpression' && n.callee.property.name === 'some').length, 'pemeriksaan window ada tak ditemukan');
    assert.equal(calls(fn, (n) => n.callee.name === 'cloneWindowArgs').length, 1);
    assert.equal(calls(fn, (n) => n.callee.name === 'saveWindowLayout').length, 1);
    assert.equal(calls(fn, (n) => n.callee.name === 'restoreWindow' || n.callee.name === 'focusWindow').length, 0);
    assert.equal(calls(fn, memberCall('windowArgs', 'deliver')).length, 0);
});
