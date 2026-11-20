// node --test — DBML to erDiagram checked against the real @dbml/parse and mermaid parser, no mocks.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as dbmlParse from '@dbml/parse';
import mermaid from 'mermaid';
import { Marked, marked, Renderer } from 'marked';

import {
    DIAGRAM_KINDS, MERMAID_CONFIG, PURIFY_CONFIG, dbmlToMermaid, diagramKindOf, hasExternalImage, isExternalLink, isFragmentRef, scopedCssText, stripExternalCssUrls,
    mermaidThemeConfig,
    PRINT_FONT_FAMILY,
} from '../diagram.js';
import { diagramPlaceholder, safeRenderer } from '../markdown.js';

mermaid.initialize({ ...MERMAID_CONFIG, secure: [...MERMAID_CONFIG.secure] });

const SCHEMA = `
Enum status {
  active [note: 'aktif']
  inactive
}

Table users {
  id integer [pk, increment]
  email varchar(255) [unique, not null, note: 'login']
  status status [default: 'active']
  Note: 'pengguna'
}

Table posts {
  id int [pk]
  user_id int [ref: > users.id]
  title "varchar(100)"
}

Table tags {
  id int [pk]
}

Table post_tags {
  post_id int
  tag_id int
  indexes {
    (post_id, tag_id) [pk]
  }
}

Ref: post_tags.post_id > posts.id
Ref: post_tags.tag_id > tags.id
`;

const convert = (source) => dbmlToMermaid(dbmlParse, source);
const entityId = (text, name) => text.match(new RegExp(`(e\\d+)\\["${name}"\\]`))?.[1];
const entityBody = (text, name) => text.split(`[\"${name}\"] {`)[1].split('    }')[0];

test('1-N relation from the one side to the many side; nullable FK makes the one side |o', () => {
    const { text } = convert(SCHEMA);
    const users = entityId(text, 'users');
    const posts = entityId(text, 'posts');
    assert.ok(text.startsWith('erDiagram\n'));
    assert.match(text, new RegExp(`${users} \\|o--o\\{ ${posts} : "user_id → id"`));
    assert.match(text, /e3 \}o--\|\| e1 : "post_id → id"/);

    const wajib = convert('Table a {\n  id int [pk]\n}\nTable b {\n  a_id int [not null, ref: > a.id]\n}').text;
    assert.match(wajib, /e0 \|\|--o\{ e1/);
});

test('PK, FK and UK attach to the right columns, including composite PK from an index', () => {
    const { text } = convert(SCHEMA);
    assert.match(entityBody(text, 'users'), /integer id PK\n/);
    assert.match(entityBody(text, 'users'), /varchar\(255\) email UK\n/);
    assert.match(entityBody(text, 'posts'), /int user_id FK\n/);
    assert.match(entityBody(text, 'post_tags'), /int post_id PK, FK\n/);
    assert.match(entityBody(text, 'post_tags'), /int tag_id PK, FK\n/);
});

test('1-1 and N-N cardinality', () => {
    const { text } = convert('Table a {\n  id int [pk]\n}\nTable b {\n  id int [pk]\n  a_id int\n}\nTable c {\n  id int [pk]\n}\nRef: a.id - b.a_id\nRef: b.id <> c.id');
    assert.match(text, /e0 \|o--\|\| e1/);
    assert.match(text, /e1 \}o--o\{ e2/);
    assert.match(entityBody(text, 'b'), /int a_id FK\n/);
});

test('conversion result passes the mermaid parser', async () => {
    assert.deepEqual(await mermaid.parse(convert(SCHEMA).text), { diagramType: 'er', config: {} });
});

test('names that clash with erDiagram tokens still parse', async () => {
    const { text } = convert('Table "order" {\n  pk int [pk]\n  fk int\n  "end" "timestamp with time zone"\n  one int\n  "2nd" "numeric(10,2)"\n}');
    await assert.doesNotReject(mermaid.parse(text));
    assert.match(text, /_pk PK/);
    assert.match(text, /timestamp_with_time_zone end\n/);
});

test('note, index, enum and default come out as structured details', () => {
    const { details } = convert(SCHEMA);
    assert.deepEqual(details.tables, [{ name: 'users', note: 'pengguna' }]);
    assert.deepEqual(details.enums, [{ name: 'status', values: [{ name: 'active', note: 'aktif' }, { name: 'inactive', note: null }], note: null }]);
    assert.deepEqual(details.indexes, [{ table: 'post_tags', name: null, columns: ['post_id', 'tag_id'], unique: false, pk: true, type: null, note: null }]);
    const col = (name) => details.columns.find((c) => c.column === name);
    assert.equal(col('status').default, "'active'");
    assert.equal(col('email').note, 'login');
    assert.equal(col('email').notNull, true);
    assert.equal(col('id').increment, true);
});

test('TablePartial is injected in place; table-owned columns win over the partial', async () => {
    const { text, details } = convert(`TablePartial stamps {
  id varchar
  created_at timestamp [default: \`now()\`, not null]
  indexes {
    created_at
  }
  Note: 'jejak waktu'
}
Table events {
  id bigint [pk]
  ~stamps
  name text
}`);
    await assert.doesNotReject(mermaid.parse(text));
    assert.match(entityBody(text, 'events'), /^\n        bigint id PK\n        timestamp created_at\n        text name\n$/);
    assert.deepEqual(details.tables, [{ name: 'events', note: 'jejak waktu' }]);
    assert.equal(details.columns.find((c) => c.column === 'created_at').default, '`now()`');
    assert.deepEqual(details.indexes.map((i) => [i.table, i.columns]), [['events', ['created_at']]]);
});

test('inline ref across schema.table is recorded once even if rawDb also lists it in refs; schema-qualified tables use qualified names', async () => {
    const { text } = convert(`Table auth.users {
  id int [pk]
}
Table posts {
  id int [pk]
  author_id int [not null, ref: > auth.users.id]
}`);
    await assert.doesNotReject(mermaid.parse(text));
    assert.ok(text.includes('e0["auth.users"] {'));
    assert.equal(text.match(/--/g).length, 1);
    assert.match(text, /e0 \|\|--o\{ e1 : "author_id → id"/);
    assert.match(entityBody(text, 'posts'), /int author_id FK\n/);
});

test('simplified column/type names are recorded in details', () => {
    const { details } = convert('Table t {\n  "nama lengkap" "character varying"\n  ok int\n}');
    const row = details.columns.find((c) => c.column === 'nama lengkap');
    assert.equal(row.shownAs, 'character_varying nama_lengkap');
    assert.equal(details.columns.find((c) => c.column === 'ok'), undefined);
});

test('DBML parse errors carry a message and line number', () => {
    const result = convert('Table users {\n  id int [pk]\n  email varchar [unique\n}');
    assert.ok(result.error);
    assert.equal(typeof result.error.message, 'string');
    assert.equal(result.error.line, 4);
    assert.equal(result.error.column, 1);
    assert.equal(result.text, undefined);
});

test('malicious table name becomes quoted text only, without breaking syntax', async () => {
    const { text } = convert('Table "<img src=x onerror=alert(1)>" {\n  id int\n}\nTable "a\\"] { x int } e9[\\"b" {\n  id int\n}');
    await assert.doesNotReject(mermaid.parse(text));
    assert.equal((text.match(/\{\n/g) ?? []).length, 2);
    assert.ok(!/\["[^"\n]*"[^\n]*"\]/.test(text));
});

test('mermaid config is strict and locks keys that loosen rendering', () => {
    assert.equal(MERMAID_CONFIG.securityLevel, 'strict');
    assert.equal(MERMAID_CONFIG.htmlLabels, false);
    assert.equal(MERMAID_CONFIG.startOnLoad, false);
    for (const key of ['securityLevel', 'htmlLabels', 'dompurifyConfig', 'themeCSS', 'secure']) {
        assert.ok(MERMAID_CONFIG.secure.includes(key), key);
    }
    assert.deepEqual(PURIFY_CONFIG.USE_PROFILES, { svg: true, svgFilters: true });
    assert.equal(PURIFY_CONFIG.USE_PROFILES.html, undefined);
});

test('keys that trigger remote fetch or loosen rendering cannot be changed by a directive', () => {
    for (const key of ['fontFamily', 'altFontFamily', 'themeVariables', 'themeCSS', 'htmlLabels', 'dompurifyConfig']) {
        assert.ok(MERMAID_CONFIG.secure.includes(key), key);
    }
    for (const tag of ['image', 'feImage']) assert.ok(PURIFY_CONFIG.FORBID_TAGS.includes(tag), tag);
});

test('SVG links are only http/https/mailto; other element hrefs are fragments only', () => {
    for (const ok of ['https://x.test', 'http://x.test/a', 'mailto:a@b.test']) assert.equal(isExternalLink(ok), true, ok);
    for (const no of ['javascript:alert(1)', '/lokal', '#a', 'data:text/html,x', '', null]) assert.equal(isExternalLink(no), false, String(no));
    assert.equal(isFragmentRef(' #marker'), true);
    assert.equal(isFragmentRef('http://evil.test/p.png'), false);
});

test('mermaid image nodes are rejected before render, since mermaid downloads them before sanitizing', () => {
    assert.equal(hasExternalImage('flowchart LR\nA@{ img: "http://evil.test/p.png", label: "x" }'), true);
    assert.equal(hasExternalImage('flowchart LR\nA@{ label: "}", "img" : "http://evil.test/p.png" }'), true);
    assert.equal(hasExternalImage('flowchart LR\nA@{ shape: rect }\nA --> B'), false);
    assert.equal(hasExternalImage('graph TD\n  A["img: biasa"] --> B'), false);
});

test('<style> rules outside the SVG #id are dropped, @keyframes kept', () => {
    const rule = (selectorText, cssText = `${selectorText}{x:y}`) => ({ type: 1, selectorText, cssText });
    const sheet = {
        cssRules: [
            rule('#d-a-1'),
            rule('#d-a-1 .node rect, #d-a-1 .edge'),
            rule('body'),
            rule('#d-a-1 .x, .lepas'),
            rule('#d-a-10 .x'),
            { type: 7, cssText: '@keyframes dash{to{stroke-dashoffset:0}}' },
            { type: 3, cssText: '@import url("https://evil.test/a.css");' },
        ],
    };
    assert.equal(scopedCssText(sheet, 'd-a-1'), '#d-a-1{x:y}\n#d-a-1 .node rect, #d-a-1 .edge{x:y}\n@keyframes dash{to{stroke-dashoffset:0}}');
});

test('remote url() in CSS is dropped, fragment references kept', () => {
    assert.equal(stripExternalCssUrls('fill:url(#grad);stroke:red'), 'fill:url(#grad);stroke:red');
    assert.equal(stripExternalCssUrls('fill:url( "#g" )'), 'fill:url( "#g" )');
    assert.equal(stripExternalCssUrls('background:url(https://evil.test/x.png)'), 'background:none');
    assert.equal(stripExternalCssUrls("background:URL('javascript:alert(1)')"), 'background:none');
    assert.equal(stripExternalCssUrls('background:u\\72l(https://evil.test)'), 'background:u72l(https://evil.test)');
    assert.equal(stripExternalCssUrls('@import "https://evil.test/a.css"; .x{}'), ' .x{}');
    assert.equal(stripExternalCssUrls('b:image-set("https://evil.test/a.png" 1x)'), 'b:none');
    assert.ok(!/url\((?!#)/i.test(stripExternalCssUrls('a:url("x" b:url(https://e.test')));
});

test('diagramKindOf only recognizes mermaid and dbml', () => {
    assert.deepEqual([...DIAGRAM_KINDS], ['mermaid', 'dbml']);
    assert.equal(diagramKindOf('Mermaid'), 'mermaid');
    assert.equal(diagramKindOf('dbml title="x"'), 'dbml');
    assert.equal(diagramKindOf('js'), null);
    assert.equal(diagramKindOf(undefined), null);
});

const md = marked.setOptions({});
md.use({ gfm: true, breaks: true, renderer: safeRenderer({ Renderer }) });

test('fenced mermaid/dbml become placeholders with an encoded source', () => {
    const jahat = 'graph TD\n  A["<img src=x onerror=alert(1)>"] --> B\n  click A "javascript:alert(1)"';
    const html = md.parse('```mermaid\n' + jahat + '\n```');
    const source = html.match(/data-source="([^"]*)"/)[1];
    assert.equal(decodeURIComponent(source), jahat);
    assert.ok(!/[<>&"]/.test(source));
    assert.ok(html.includes('data-dlabsos-diagram="mermaid"'));
    assert.ok(!html.includes('<img'));
    assert.ok(html.includes('&lt;img src=x onerror=alert(1)&gt;'));
    assert.ok(md.parse('```dbml\nTable a {\n}\n```').includes('data-dlabsos-diagram="dbml"'));
});

test('plain code blocks are unchanged by the diagram hook', () => {
    const fence = '```js\nconst a = "<b>";\n```';
    const plain = new Marked({ gfm: true, breaks: true });
    assert.equal(md.parse(fence), plain.parse(fence));
    assert.equal(md.parse('    indented <x>'), plain.parse('    indented <x>'));
});

test('placeholder still reads as a code block and rejects unknown kinds', () => {
    assert.equal(
        diagramPlaceholder('dbml', 'Table "a" {}\n'),
        '<div class="dlabsos-diagram-source" data-dlabsos-diagram="dbml" data-source="Table%20%22a%22%20%7B%7D">'
            + '<pre><code class="language-dbml">Table "a" {}\n</code></pre></div>\n',
    );
    assert.throws(() => diagramPlaceholder('x" onclick="alert(1)', 'a'));
    assert.ok(md.parse('```mermaid\n\uD800\n```').includes('<pre><code'));
});

test('print theme: fixed light without workspace tokens even in a dark panel; default unchanged', () => {
    const vars = { primaryColor: '#123456', darkMode: true };
    const print = mermaidThemeConfig({ print: true, dark: true, fontFamily: 'Panel', themeVariables: vars });
    assert.equal(print.theme, 'neutral');
    assert.equal(print.fontFamily, PRINT_FONT_FAMILY);
    assert.equal(print.themeVariables, undefined);
    assert.equal(print.securityLevel, 'strict');
    assert.ok(print.secure.includes('theme') && print.secure.includes('darkMode'));
    assert.ok(MERMAID_CONFIG.secure.every((key) => print.secure.includes(key)));

    const workspace = mermaidThemeConfig({ dark: true, fontFamily: 'Panel', themeVariables: vars });
    assert.equal(workspace.theme, 'base');
    assert.deepEqual(workspace.themeVariables, { ...vars, fontFamily: 'Panel' });
    assert.equal(mermaidThemeConfig({ dark: true, fontFamily: 'Panel' }).theme, 'dark');
    assert.equal(mermaidThemeConfig({ fontFamily: 'Panel' }).theme, 'neutral');
    assert.deepEqual(workspace.secure, [...MERMAID_CONFIG.secure]);
});
