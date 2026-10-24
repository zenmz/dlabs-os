// node --test — diagnostics atas Text CodeMirror sungguhan, tokenizer atas StringStream, completions atas CompletionContext sungguhan.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { EditorState, Text } from '@codemirror/state';
import { StringStream } from '@codemirror/language';
import { CompletionContext, insertBracket, pickedCompletion } from '@codemirror/autocomplete';

import {
    cleanText,
    closerOverlap,
    compileTrigger,
    completionDebounce,
    createCompletionSource,
    createQueryRunner,
    dbmlStreamParser,
    mapDiagnostics,
    matchTrigger,
    mermaidStreamParser,
    normalizeEol,
    positionOf,
    swallowingApply,
    toCompletionOptions,
} from '../codeEditor.js';

const doc = Text.of(['Table users {', '  id int [pk]', '}', '']);

function tokens(parser, source) {
    const state = parser.startState();
    const out = [];
    for (const line of source.split('\n')) {
        const stream = new StringStream(line, 4, 2);
        while (!stream.eol()) {
            const style = parser.token(stream, state);
            const text = line.slice(stream.start, stream.pos);
            if (style && text.trim()) out.push([style, text.trim()]);
            stream.start = stream.pos;
        }
    }
    return out;
}

const styleOf = (list, text) => list.find(([, t]) => t === text)?.[0];

test('positionOf: baris/kolom 1-based, dijepit di luar dokumen, null tanpa baris', () => {
    assert.equal(positionOf(doc, 1, 1), 0);
    assert.equal(positionOf(doc, 2, 3), 16);
    assert.equal(positionOf(doc, 2), 14);
    assert.equal(positionOf(doc, 2, 999), doc.line(2).to);
    assert.equal(positionOf(doc, 99, 1), doc.line(doc.lines).from);
    assert.equal(positionOf(doc, 0, 5), 4);
    assert.equal(positionOf(doc, -3), 0);
    assert.equal(positionOf(doc, undefined), null);
    assert.equal(positionOf(doc, 'x'), null);
});

test('mapDiagnostics: tanpa kolom satu baris penuh, kolom saja satu karakter, rentang eksplisit', () => {
    const [whole] = mapDiagnostics(doc, [{ line: 2, message: 'a' }]);
    assert.deepEqual(whole, { from: 14, to: 27, severity: 'error', message: 'a' });

    const [one] = mapDiagnostics(doc, [{ line: 2, column: 3, severity: 'warning', message: 'b' }]);
    assert.deepEqual(one, { from: 16, to: 17, severity: 'warning', message: 'b' });

    const [range] = mapDiagnostics(doc, [{ line: 1, column: 7, endLine: 2, endColumn: 5, severity: 'info', message: 'c', source: 'dbml' }]);
    assert.deepEqual(range, { from: 6, to: 18, severity: 'info', message: 'c', source: 'dbml' });

    const [sameLine] = mapDiagnostics(doc, [{ line: 1, column: 7, endColumn: 12, message: 'd' }]);
    assert.deepEqual([sameLine.from, sameLine.to], [6, 11]);

    const [toEol] = mapDiagnostics(doc, [{ line: 1, column: 7, endLine: 2, message: 'e' }]);
    assert.equal(toEol.to, doc.line(2).to);
});

test('mapDiagnostics: di luar dokumen dijepit, baris kosong jadi titik, ujung terbalik tak melewati awal', () => {
    const [beyond] = mapDiagnostics(doc, [{ line: 50, column: 4, message: 'x' }]);
    assert.deepEqual([beyond.from, beyond.to], [doc.length, doc.length]);

    const [reversed] = mapDiagnostics(doc, [{ line: 2, column: 6, endLine: 1, endColumn: 1, message: 'y' }]);
    assert.equal(reversed.to, reversed.from);

    const [eolColumn] = mapDiagnostics(doc, [{ line: 1, column: 500, message: 'z' }]);
    assert.deepEqual([eolColumn.from, eolColumn.to], [doc.line(1).to, doc.line(1).to]);
});

test('mapDiagnostics: severitas tak dikenal jadi error, item tanpa baris dibuang, urut stabil per posisi', () => {
    const out = mapDiagnostics(doc, [
        { line: 2, column: 3, message: 'kedua', severity: 'fatal' },
        { message: 'tanpa baris' },
        null,
        { line: 1, column: 1, message: 'pertama' },
        { line: 2, column: 3, message: 'kedua-b', severity: 'info' },
    ]);
    assert.deepEqual(out.map((d) => d.message), ['pertama', 'kedua', 'kedua-b']);
    assert.equal(out[1].severity, 'error');
    assert.deepEqual(mapDiagnostics(doc, null), []);
});

test('tokenizer mermaid: jenis diagram, kata kunci, arah, panah, komentar, direktif, string', () => {
    const list = tokens(mermaidStreamParser, [
        '%%{init: {"theme": "dark"}}%%',
        'flowchart LR',
        '  %% catatan',
        '  A[Mulai] -->|ya| B("Selesai")',
        '  B -.-> C',
        '  subgraph S',
        '  end',
        'erDiagram',
        '  USER ||--o{ POST : menulis',
        'sequenceDiagram',
        '  Alice->>Bob: halo',
    ].join('\n'));
    assert.equal(list[0][0], 'meta');
    assert.equal(styleOf(list, 'flowchart'), 'keyword');
    assert.equal(styleOf(list, 'LR'), 'atom');
    assert.equal(styleOf(list, '%% catatan'), 'comment');
    assert.equal(styleOf(list, '-->'), 'operator');
    assert.equal(styleOf(list, '-.->'), 'operator');
    assert.equal(styleOf(list, '"Selesai"'), 'string');
    assert.equal(styleOf(list, 'subgraph'), 'keyword');
    assert.equal(styleOf(list, 'end'), 'keyword');
    assert.equal(styleOf(list, '||--o{'), 'operator');
    assert.equal(styleOf(list, '->>'), 'operator');
    assert.equal(styleOf(list, 'Alice'), 'variableName');
    assert.equal(styleOf(list, '['), 'bracket');
});

test('tokenizer mermaid: direktif multi-baris tetap meta sampai penutupnya', () => {
    const list = tokens(mermaidStreamParser, '%%{init:\n  {"theme": "dark"}\n}%%\ngraph TD');
    assert.deepEqual(list.slice(0, 3).map(([s]) => s), ['meta', 'meta', 'meta']);
    assert.equal(styleOf(list, 'graph'), 'keyword');
});

test('tokenizer dbml: kata kunci, kolom & tipe, setting, string, komentar, relasi', () => {
    const list = tokens(dbmlStreamParser, [
        '// skema',
        'Table users as U {',
        '  id integer [pk, increment]',
        "  email varchar [not null, note: 'login']",
        '  Note: \'pengguna\'',
        '  indexes {',
        '    (id, email) [unique]',
        '  }',
        '}',
        '/* banyak',
        '   baris */',
        'Ref: posts.user_id > users.id',
        'Enum status {',
        '  active',
        '}',
    ].join('\n'));
    assert.equal(styleOf(list, '// skema'), 'comment');
    assert.equal(styleOf(list, 'Table'), 'keyword');
    assert.equal(styleOf(list, 'as'), 'keyword');
    assert.equal(styleOf(list, 'id'), 'propertyName');
    assert.equal(styleOf(list, 'integer'), 'typeName');
    assert.equal(styleOf(list, 'pk'), 'keyword');
    assert.equal(styleOf(list, 'increment'), 'keyword');
    assert.equal(styleOf(list, 'varchar'), 'typeName');
    assert.equal(styleOf(list, "'login'"), 'string');
    assert.equal(styleOf(list, 'Note'), 'keyword');
    assert.equal(styleOf(list, 'indexes'), 'keyword');
    assert.equal(styleOf(list, 'unique'), 'keyword');
    assert.equal(styleOf(list, '/* banyak'), 'comment');
    assert.equal(styleOf(list, 'baris */'), 'comment');
    assert.equal(styleOf(list, 'Ref'), 'keyword');
    assert.equal(styleOf(list, '>'), 'operator');
    assert.equal(styleOf(list, 'active'), 'propertyName');
    assert.equal(list.filter(([s, t]) => s === 'bracket' && t === '}').length, 3);
});

test('tokenizer dbml: string tiga-kutip multi-baris tetap string', () => {
    const list = tokens(dbmlStreamParser, "Note: '''\n  isi\n'''\nTable t {}");
    assert.deepEqual(list.filter(([s]) => s === 'string').map(([, t]) => t), ["'''", 'isi', "'''"]);
    assert.equal(styleOf(list, 'Table'), 'keyword');
});

test('mapDiagnostics: kolom UTF-16 tak membelah pasangan surrogate', () => {
    const emoji = Text.of(['x😀y']);
    const [one] = mapDiagnostics(emoji, [{ line: 1, column: 2, message: 'emoji' }]);
    assert.deepEqual([one.from, one.to], [1, 3]);

    const [midStart] = mapDiagnostics(emoji, [{ line: 1, column: 3, message: 'tengah' }]);
    assert.deepEqual([midStart.from, midStart.to], [1, 3]);

    const [midEnd] = mapDiagnostics(emoji, [{ line: 1, column: 1, endColumn: 3, message: 'ujung' }]);
    assert.deepEqual([midEnd.from, midEnd.to], [0, 3]);

    assert.equal(positionOf(emoji, 1, 3), 1);
    assert.equal(positionOf(emoji, 1, 4), 3);
});

test('normalizeEol: CRLF dan CR jadi LF seperti dokumen CodeMirror', () => {
    assert.equal(normalizeEol('a\r\nb\rc\nd'), 'a\nb\nc\nd');
    assert.equal(normalizeEol('a\r\nb'), Text.of(['a', 'b']).toString());
    assert.equal(normalizeEol(null), '');
});

function stateGrowth(parser, line, count) {
    const state = parser.startState();
    const kept = [];
    globalThis.gc?.();
    const before = process.memoryUsage().heapUsed;
    for (let i = 0; i < count; i++) {
        const stream = new StringStream(line, 4, 2);
        while (!stream.eol()) {
            parser.token(stream, state);
            stream.start = stream.pos;
        }
        const copy = parser.copyState(state);
        if (i % 100 === 0) kept.push(copy);
    }
    globalThis.gc?.();
    return { state, kept, mb: (process.memoryUsage().heapUsed - before) / 1048576 };
}

test('tokenizer: state berukuran tetap walau 200 rb baris `{` tak tertutup (state disalin per baris)', () => {
    for (const [parser, line] of [[dbmlStreamParser, '{'], [dbmlStreamParser, 'Table t {'], [mermaidStreamParser, '{']]) {
        const { state, kept, mb } = stateGrowth(parser, line, 200000);
        assert.ok(Object.values(state).every((v) => v === null || typeof v !== 'object'), `${parser.name}: state hanya berisi nilai primitif`);
        assert.ok(mb < 20, `${parser.name}: memori tumbuh ${mb.toFixed(1)} MB`);
        assert.equal(kept.length, 2000);
    }
    assert.equal(stateGrowth(dbmlStreamParser, '{', 10).state.depth, 10);
});

const WIKI = /\[\[([^\]\n]*)$/;

test('compileTrigger: regex selalu dibungkus berlabuh, flag g/y dibuang, string jadi awalan literal', () => {
    assert.equal(compileTrigger(WIKI).source, `(?:${WIKI.source})$`);
    const loose = compileTrigger(/@(\w*)/g);
    assert.equal(loose.flags.includes('g'), false);
    assert.equal(matchTrigger('a @b c', loose), null);
    assert.deepEqual(matchTrigger('a @bo', loose), { from: 2, query: 'bo' });
    const lit = compileTrigger('$.');
    assert.deepEqual(matchTrigger('x $.na', lit), { from: 2, query: 'na' });
    assert.equal(matchTrigger('x $.na b', lit), null);
    assert.equal(compileTrigger(''), null);
    assert.equal(compileTrigger(42), null);
    assert.equal(matchTrigger('apa saja', null), null);
});

test('matchTrigger: grup 1 jadi query, tanpa grup seluruh cocokan, stabil dipanggil berulang', () => {
    const re = compileTrigger(WIKI);
    assert.deepEqual(matchTrigger('lihat [[Spe', re), { from: 6, query: 'Spe' });
    assert.deepEqual(matchTrigger('[[', re), { from: 0, query: '' });
    assert.equal(matchTrigger('[[Spec]] lalu', re), null);
    assert.deepEqual(matchTrigger('lihat [[Spe', re), { from: 6, query: 'Spe' });
    assert.deepEqual(matchTrigger('tag #ab', compileTrigger(/#\w+$/)), { from: 4, query: '#ab' });
});

test('matchTrigger: alternasi berlabuh di kedua cabang, query = grup pertama yang terisi, grup opsional', () => {
    const alt = compileTrigger(/#(\w*)|@(\w*)$/);
    assert.deepEqual(matchTrigger('a #tag', alt), { from: 2, query: 'tag' });
    assert.deepEqual(matchTrigger('a @bu', alt), { from: 2, query: 'bu' });
    assert.equal(matchTrigger('a #tag lalu', alt), null);
    const opt = compileTrigger(/:(?:(\w+)\.)?(\w*)/);
    assert.deepEqual(matchTrigger('x :mod.fn', opt), { from: 2, query: 'mod' });
    assert.deepEqual(matchTrigger('x :fn', opt), { from: 2, query: 'fn' });
    assert.deepEqual(matchTrigger('x :', opt), { from: 2, query: '' });
});

test('toCompletionOptions: label teks, insert jadi apply, kind disaring, item cacat dibuang', () => {
    const out = toCompletionOptions([
        { label: 'Spec A', detail: 'docs/a.md', insert: '[[Spec A]]', kind: 'text' },
        { label: '<b>x</b>', insert: '', kind: 'bad"><img' },
        { label: '' },
        null,
        'string',
        { label: 7, detail: 0, insert: 9, kind: 'class property' },
    ]);
    const plain = out.map(({ apply, ...rest }) => (assert.equal(typeof apply, 'function'), rest));
    assert.deepEqual(plain, [
        { label: 'Spec A', detail: 'docs/a.md', type: 'text' },
        { label: '<b>x</b>' },
        { label: '7', detail: '0', type: 'class property' },
    ]);
    assert.equal('info' in out[0], false);
    assert.equal(applied('<b>x</b>', out[1]), '<b>x</b>');
    assert.equal(applied('9', out[2]), '9');
    assert.deepEqual(toCompletionOptions(null), []);
    assert.deepEqual(toCompletionOptions({ label: 'a' }), []);
});

test('toCompletionOptions: maks. 200 item, label/detail dipotong 200 karakter tanpa membelah surrogate, kontrol & bidi dibuang', () => {
    const many = Array.from({ length: 250 }, (_, i) => ({ label: `n${i}` }));
    assert.equal(toCompletionOptions(many).length, 200);
    const [opt] = toCompletionOptions([{ label: 'a\u202Eb\u2066c\u0007d\ne', detail: 'x'.repeat(300) }]);
    assert.equal(opt.label, 'abcde');
    assert.equal(opt.detail.length, 200);
    assert.equal(cleanText('x'.repeat(199) + '😀'), 'x'.repeat(199));
    assert.equal(toCompletionOptions([{ label: '\u202E\u0000' }]).length, 0);
});

test('closerOverlap: hanya awalan berisi penutup yang juga akhiran insert', () => {
    assert.equal(closerOverlap('[[Note]]', ']] tail'), 2);
    assert.equal(closerOverlap('[[Note]]', '] tail'), 1);
    assert.equal(closerOverlap('Note', ']] tail'), 0);
    assert.equal(closerOverlap('f()', ')'), 1);
    assert.equal(closerOverlap('[[Note]]', ' tail'), 0);
    assert.equal(closerOverlap('a]]', 'x]]'), 0);
});

const headlessView = (state) => ({
    state,
    dispatch(spec) {
        this.state = this.state.update(spec).state;
        this.last = spec;
    },
});

const applied = (doc, option, from = 0, to = doc.length, cursor = to) => {
    const view = headlessView(EditorState.create({ doc, selection: { anchor: cursor } }));
    option.apply(view, option, from, to);
    return view.state.doc.toString();
};

test('swallowingApply: kasus [[n|]] tail menelan penutup otomatis, tanpa penutup tak menelan apa pun', () => {
    let state = EditorState.create({ doc: 'lihat ', selection: { anchor: 6 } });
    for (let i = 0; i < 2; i++) state = insertBracket(state, '[').state;
    state = state.update({ changes: { from: state.selection.main.head, insert: 'n' }, selection: { anchor: state.selection.main.head + 1 } }).state;
    state = state.update({ changes: { from: state.doc.length, insert: ' tail' } }).state;
    assert.equal(state.doc.toString(), 'lihat [[n]] tail');
    const cursor = state.selection.main.head;
    const run = (insert, st) => {
        const view = headlessView(st);
        const completion = { label: 'Note A' };
        swallowingApply(insert)(view, completion, 6, cursor);
        assert.equal(view.last.annotations.value, completion);
        assert.equal(view.last.annotations.type, pickedCompletion);
        return view.state;
    };
    const full = run('[[Note A]]', state);
    assert.equal(full.doc.toString(), 'lihat [[Note A]] tail');
    assert.equal(full.selection.main.head, 'lihat [[Note A]]'.length);
    assert.equal(run('Note B', state).doc.toString(), 'lihat Note B]] tail');
    const manual = EditorState.create({ doc: 'lihat [[n tail', selection: { anchor: 9 } });
    const view = headlessView(manual);
    swallowingApply('[[Note A]]')(view, { label: 'Note A' }, 6, 9);
    assert.equal(view.state.doc.toString(), 'lihat [[Note A]] tail');
});

test('completionDebounce: bawaan 120ms, negatif/NaN jatuh ke bawaan, dijepit 50–2000ms', () => {
    assert.equal(completionDebounce({}), 120);
    assert.equal(completionDebounce(null), 120);
    assert.equal(completionDebounce({ debounceMs: 0 }), 50);
    assert.equal(completionDebounce({ debounceMs: -5 }), 120);
    assert.equal(completionDebounce({ debounceMs: 'x' }), 120);
    assert.equal(completionDebounce({ debounceMs: 99999 }), 2000);
});

const deferred = () => {
    let resolve;
    const promise = new Promise((r) => (resolve = r));
    return { promise, resolve };
};

test('createQueryRunner: kueri baru membatalkan yang lama, hasil basi jadi null', async () => {
    const runner = createQueryRunner();
    const signals = [];
    const gates = [deferred(), deferred()];
    const source = (q, { signal }) => {
        signals.push(signal);
        return gates[signals.length - 1].promise.then(() => [{ label: q }]);
    };
    const first = runner.run(source, 'a');
    const second = runner.run(source, 'ab');
    await new Promise((r) => setImmediate(r));
    assert.equal(signals[0].aborted, true);
    gates[0].resolve();
    gates[1].resolve();
    assert.equal(await first, null);
    assert.deepEqual(await second, [{ label: 'ab' }]);
    assert.equal(signals[1].aborted, false);
});

test('createQueryRunner: debounce membuang kueri yang tersusul tanpa memanggil sumber', async () => {
    const runner = createQueryRunner();
    const calls = [];
    const source = async (q) => (calls.push(q), [{ label: q }]);
    const a = runner.run(source, 'a', { debounceMs: 20 });
    const b = runner.run(source, 'ab', { debounceMs: 20 });
    assert.equal(await a, null);
    assert.deepEqual(await b, [{ label: 'ab' }]);
    assert.deepEqual(calls, ['ab']);
});

test('createQueryRunner: galat sumber (sinkron/async) → null; sinyal luar batal menyelesaikan kueri meski sumber mengabaikan signal', async () => {
    const runner = createQueryRunner();
    assert.equal(await runner.run(() => { throw new Error('x'); }, 'q'), null);
    assert.equal(await runner.run(async () => { throw new Error('x'); }, 'q'), null);
    const outer = new AbortController();
    let seen;
    const pending = runner.run((q, { signal }) => ((seen = signal), new Promise(() => {})), 'q', { signal: outer.signal });
    await new Promise((r) => setImmediate(r));
    outer.abort();
    assert.equal(seen.aborted, true);
    assert.equal(await pending, null);
});

const contextAt = (text) => {
    const state = EditorState.create({ doc: text, selection: { anchor: text.length } });
    return new CompletionContext(state, text.length, false);
};

test('createCompletionSource: rentang mencakup teks pemicu, filter mati, apply = insert', async () => {
    const queries = [];
    const config = {
        trigger: WIKI,
        debounceMs: 0,
        source: async (q) => (queries.push(q), [{ label: 'Spec A', detail: 'a', insert: '[[Spec A]]' }]),
    };
    const source = createCompletionSource(() => config);
    const text = 'baris satu\nlihat [[Sp';
    const result = await source(contextAt(text));
    assert.deepEqual(queries, ['Sp']);
    assert.equal(result.from, text.indexOf('[['));
    assert.equal(result.to, text.length);
    assert.equal(result.filter, false);
    assert.equal(result.options.length, 1);
    assert.equal(result.options[0].label, 'Spec A');
    assert.equal(result.options[0].detail, 'a');
    assert.equal(applied(text, result.options[0], result.from, result.to), 'baris satu\nlihat [[Spec A]]');
    assert.equal(await source(contextAt('tanpa pemicu')), null);
    assert.equal(queries.length, 1);
});

test('createCompletionSource: konfigurasi dibaca ulang tiap kueri; null/kosong/galat tak menghasilkan saran', async () => {
    let config = { trigger: '@', debounceMs: 0, source: async (q) => [{ label: `u-${q}` }] };
    const source = createCompletionSource(() => config);
    assert.equal((await source(contextAt('hai @bu'))).options[0].label, 'u-bu');
    config = { trigger: '#', debounceMs: 0, source: async (q) => [{ label: `t-${q}` }] };
    assert.equal(await source(contextAt('hai @bu')), null);
    assert.equal((await source(contextAt('hai #x'))).options[0].label, 't-x');
    config = { trigger: '#', debounceMs: 0, source: async () => [] };
    assert.equal(await source(contextAt('#x')), null);
    config = { trigger: '#', debounceMs: 0, source: async () => { throw new Error('jaringan'); } };
    assert.equal(await source(contextAt('#x')), null);
    config = null;
    assert.equal(await source(contextAt('#x')), null);
});

test('createCompletionSource: kueri yang tersusul kueri baru berakhir null', async () => {
    const gate = deferred();
    let calls = 0;
    const config = {
        trigger: WIKI,
        debounceMs: 0,
        source: (q) => (++calls === 1 ? gate.promise.then(() => [{ label: 'basi' }]) : Promise.resolve([{ label: q }])),
    };
    const source = createCompletionSource(() => config);
    const old = source(contextAt('[[a'));
    await new Promise((r) => setTimeout(r, 80));
    assert.equal(calls, 1);
    const fresh = await source(contextAt('[[ab'));
    gate.resolve();
    assert.equal(await old, null);
    assert.equal(fresh.options[0].label, 'ab');
});
