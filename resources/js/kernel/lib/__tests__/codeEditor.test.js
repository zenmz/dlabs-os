// node --test — pemetaan diagnostics diuji atas Text CodeMirror sungguhan, tokenizer atas StringStream sungguhan.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Text } from '@codemirror/state';
import { StringStream } from '@codemirror/language';

import { dbmlStreamParser, mapDiagnostics, mermaidStreamParser, normalizeEol, positionOf } from '../codeEditor.js';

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
