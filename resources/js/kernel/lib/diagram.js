import { isSafeHref } from './markdown.js';

export const DIAGRAM_KINDS = Object.freeze(['mermaid', 'dbml']);

export const MAX_TEXT_SIZE = 50000;

export const diagramKindOf = (lang) => {
    const word = String(lang ?? '').trim().split(/\s+/)[0].toLowerCase();
    return DIAGRAM_KINDS.includes(word) ? word : null;
};

// Sumber diagram ditulis anggota lain (termasuk klien), jadi kunci yang melonggarkan render dikunci dari direktif %%{init}%%.
export const MERMAID_CONFIG = Object.freeze({
    startOnLoad: false,
    securityLevel: 'strict',
    htmlLabels: false,
    suppressErrorRendering: true,
    maxTextSize: MAX_TEXT_SIZE,
    secure: [
        'secure', 'securityLevel', 'startOnLoad', 'maxTextSize', 'suppressErrorRendering', 'maxEdges',
        'htmlLabels', 'dompurifyConfig', 'themeCSS', 'themeVariables', 'fontFamily', 'altFontFamily',
    ],
});

export const PURIFY_CONFIG = Object.freeze({
    USE_PROFILES: { svg: true, svgFilters: true },
    FORBID_TAGS: ['image', 'feImage', 'feimage'],
});

export const isExternalLink = (href) => isSafeHref(href) && /^(https?:|mailto:)/i.test(String(href).trim());

export const isFragmentRef = (value) => String(value ?? '').trim().startsWith('#');

/**
 * Menyisakan rule `<style>` mermaid yang selektornya ter-scope ke `#{svgId}`, plus `@keyframes`.
 *
 * @param {{cssRules: Iterable<CSSRule>}} sheet stylesheet yang sudah diurai (`CSSStyleSheet`)
 */
export function scopedCssText(sheet, svgId) {
    const prefix = `#${svgId}`;
    const scoped = (selector) => selector === prefix || (selector.startsWith(prefix) && /^[\s.:[>+~]/.test(selector.slice(prefix.length)));
    const kept = [];
    for (const rule of sheet.cssRules ?? []) {
        if (rule.type === 7 || /^@(-webkit-)?keyframes\b/i.test(rule.cssText ?? '')) kept.push(rule.cssText);
        else if (rule.selectorText && rule.selectorText.split(',').every((sel) => scoped(sel.trim()))) kept.push(rule.cssText);
    }
    return kept.join('\n');
}

// Backslash dibuang dulu: escape CSS (`u\72l(`) bisa menyelundupkan url() remote melewati pola di bawahnya.
export const stripExternalCssUrls = (css) =>
    String(css ?? '')
        .replace(/\\/g, '')
        .replace(/@import[^;]*;?/gi, '')
        .replace(/(?:-webkit-)?image-set\([^)]*\)/gi, 'none')
        .replace(/url\((?!\s*['"]?\s*#)\s*(?:'[^']*'|"[^"]*"|[^)'"]*)\s*\)/gi, 'none')
        .replace(/url\((?!\s*['"]?\s*#)/gi, 'invalid(');

const ENTITY_WORD_FIRST = /[*A-Za-z_À-￿]/;
const ENTITY_WORD_REST = /[^A-Za-z0-9\-_[\]().,À-￿*]/g;

function attributeWord(value) {
    let word = String(value ?? '').replace(ENTITY_WORD_REST, '_');
    if (word === '' || !ENTITY_WORD_FIRST.test(word[0]) || /^(pk|fk|uk)\b/i.test(word)) word = `_${word}`;
    return word;
}

const quoted = (value) => `"${String(value ?? '').replace(/["%\\\r\n\v\b]/g, (ch) => (ch === '"' ? "'" : ' '))}"`;

const noteText = (note) => {
    const text = typeof note === 'object' && note !== null ? note.value : note;
    return typeof text === 'string' && text.trim() !== '' ? text : null;
};

function defaultText(dbdefault) {
    if (!dbdefault || dbdefault.value === undefined || dbdefault.value === null) return null;
    if (dbdefault.type === 'string') return `'${dbdefault.value}'`;
    if (dbdefault.type === 'expression') return `\`${dbdefault.value}\``;
    return String(dbdefault.value);
}

const typeName = (type) => (type?.schemaName ? `${type.schemaName}.${type.type_name}` : String(type?.type_name ?? ''));

const DEFAULT_SCHEMA = 'public';

const INLINE_RELATION = { '>': ['*', '1'], '<': ['1', '*'], '-': ['1', '1'], '<>': ['*', '*'] };

function mergePartials(table, partialsByName) {
    const own = table.fields ?? [];
    const injections = [...(table.partials ?? [])].sort((a, b) => a.order - b.order);
    const sequence = [];
    let ownIndex = 0;
    for (let slot = 0; slot < own.length + injections.length; slot++) {
        const injection = injections.find((p) => p.order === slot);
        if (injection) sequence.push(...(partialsByName.get(injection.name)?.fields ?? []).map((field) => ({ field, own: false })));
        else if (ownIndex < own.length) sequence.push({ field: own[ownIndex++], own: true });
    }
    while (ownIndex < own.length) sequence.push({ field: own[ownIndex++], own: true });

    // Kolom milik tabel menang atas partial; antar-partial yang disuntik belakangan menang (aturan DBML).
    const byName = new Map();
    for (const entry of sequence) {
        const existing = byName.get(entry.field.name);
        if (!existing) byName.set(entry.field.name, { ...entry });
        else if (!existing.own) Object.assign(existing, entry);
    }
    const fields = [...byName.values()].map((entry) => entry.field);

    const partials = injections.map((p) => partialsByName.get(p.name)).filter(Boolean);
    return {
        fields,
        indexes: [...(table.indexes ?? []), ...partials.flatMap((p) => p.indexes ?? [])],
        note: noteText(table.note) ?? partials.map((p) => noteText(p.note)).filter((n) => n !== null).pop() ?? null,
    };
}

/**
 * Sumber DBML → struktur ternormalisasi lewat `@dbml/parse` (tanpa DOM).
 *
 * @param {{Compiler: Function, MemoryProjectLayout: Function, DEFAULT_ENTRY: object}} dbmlParse modul `@dbml/parse`
 * @returns {{db: object} | {error: {message: string, line?: number, column?: number}}}
 */
export function parseDbml(dbmlParse, source) {
    const { Compiler, MemoryProjectLayout, DEFAULT_ENTRY } = dbmlParse;
    let raw;
    try {
        const layout = new MemoryProjectLayout();
        layout.setSource(DEFAULT_ENTRY, String(source ?? ''));
        const compiler = new Compiler(layout);
        const [first] = compiler.parse.errors(DEFAULT_ENTRY);
        if (first) {
            const pos = first.nodeOrToken?.startPos;
            return {
                error: {
                    message: String(first.diagnostic ?? first.message ?? first),
                    ...(Number.isInteger(pos?.line) ? { line: pos.line + 1, column: pos.column + 1 } : {}),
                },
            };
        }
        raw = compiler.parse.rawDb(DEFAULT_ENTRY) ?? {};
    } catch (e) {
        return { error: { message: String(e?.message ?? e) } };
    }

    const partialsByName = new Map((raw.tablePartials ?? []).map((p) => [p.name, p]));
    const tables = (raw.tables ?? []).map((table) => {
        const merged = mergePartials(table, partialsByName);
        return {
            schema: table.schemaName ?? DEFAULT_SCHEMA,
            name: table.name,
            note: merged.note,
            indexes: merged.indexes,
            fields: merged.fields.map((f) => ({
                name: f.name,
                type: typeName(f.type),
                pk: Boolean(f.pk),
                unique: Boolean(f.unique),
                notNull: Boolean(f.not_null),
                increment: Boolean(f.increment),
                default: defaultText(f.dbdefault),
                note: noteText(f.note),
                inlineRefs: f.inline_refs ?? [],
            })),
        };
    });

    const endpoint = (schema, table, fields, relation) => ({ schema: schema ?? DEFAULT_SCHEMA, table, fields: [...fields], relation });
    const refKey = (ends) => ends.map((e) => `${e.schema}.${e.table}(${e.fields.join(',')})`).sort().join('|');
    const refs = [];
    const seen = new Set();
    const addRef = (name, ends) => {
        const key = refKey(ends);
        if (seen.has(key)) return;
        seen.add(key);
        refs.push({ name: name ?? null, endpoints: ends });
    };
    for (const ref of raw.refs ?? []) {
        const [a, b] = ref.endpoints ?? [];
        if (a && b) addRef(ref.name, [endpoint(a.schemaName, a.tableName, a.fieldNames, a.relation), endpoint(b.schemaName, b.tableName, b.fieldNames, b.relation)]);
    }
    for (const table of tables) {
        for (const field of table.fields) {
            for (const inline of field.inlineRefs) {
                const [own, target] = INLINE_RELATION[inline.relation] ?? [];
                if (!own) continue;
                addRef(null, [endpoint(table.schema, table.name, [field.name], own), endpoint(inline.schemaName, inline.tableName, inline.fieldNames, target)]);
            }
        }
    }

    const notes = (raw.notes ?? []).map((n) => ({ name: n.name ?? null, text: noteText(n.content) })).filter((n) => n.text !== null);
    const projectNote = noteText(raw.project?.note);
    if (projectNote !== null) notes.unshift({ name: raw.project?.name ?? null, text: projectNote });

    return {
        db: {
            tables,
            refs,
            enums: (raw.enums ?? []).map((en) => ({
                schema: en.schemaName ?? DEFAULT_SCHEMA,
                name: en.name,
                note: noteText(en.note),
                values: (en.values ?? []).map((v) => ({ name: v.name, note: noteText(v.note) })),
            })),
            notes,
        },
    };
}

/**
 * DBML → Mermaid `erDiagram` tanpa DOM; yang tak muat di erDiagram dikembalikan sebagai `details`.
 *
 * @param {object} dbmlParse modul `@dbml/parse`
 * @returns {{text: string, details: object} | {error: {message: string, line?: number, column?: number}}}
 */
export function dbmlToMermaid(dbmlParse, source) {
    const parsed = parseDbml(dbmlParse, source);
    if (parsed.error) return parsed;
    const { db } = parsed;

    const tableKey = (schema, name) => `${schema}.${name}`;
    const displayName = (schema, name) => (schema !== DEFAULT_SCHEMA ? `${schema}.${name}` : name);

    const entities = new Map();
    const details = { tables: [], columns: [], indexes: [], enums: [], notes: db.notes };

    for (const table of db.tables) {
        const name = displayName(table.schema, table.name);
        const pkFromIndex = new Set();
        const ukFromIndex = new Set();

        for (const index of table.indexes) {
            const columns = (index.columns ?? []).map((c) => (c.type === 'expression' ? `\`${c.value}\`` : c.value));
            const plain = (index.columns ?? []).filter((c) => c.type !== 'expression').map((c) => c.value);
            if (index.pk) plain.forEach((c) => pkFromIndex.add(c));
            if (index.unique && plain.length === 1 && columns.length === 1) ukFromIndex.add(plain[0]);
            details.indexes.push({
                table: name,
                name: index.name ?? null,
                columns,
                unique: Boolean(index.unique),
                pk: Boolean(index.pk),
                type: index.type ?? null,
                note: noteText(index.note),
            });
        }

        const fields = table.fields.map((field) => {
            const shownType = attributeWord(field.type);
            const shownName = attributeWord(field.name);
            const renamed = shownType !== field.type || shownName !== field.name;
            if (field.default !== null || field.notNull || field.increment || field.note !== null || renamed) {
                details.columns.push({
                    table: name,
                    column: field.name,
                    type: field.type,
                    default: field.default,
                    notNull: field.notNull,
                    increment: field.increment,
                    note: field.note,
                    shownAs: renamed ? `${shownType} ${shownName}` : null,
                });
            }
            return {
                name: field.name,
                shownType,
                shownName,
                pk: field.pk || pkFromIndex.has(field.name),
                uk: field.unique || ukFromIndex.has(field.name),
                notNull: field.notNull,
                fk: false,
            };
        });

        if (table.note !== null) details.tables.push({ name, note: table.note });
        entities.set(tableKey(table.schema, table.name), { id: `e${entities.size}`, name, fields });
    }

    for (const en of db.enums) {
        details.enums.push({ name: displayName(en.schema, en.name), values: en.values, note: en.note });
    }

    const relations = [];
    for (const ref of db.refs) {
        const [a, b] = ref.endpoints;
        const left = entities.get(tableKey(a.schema, a.table));
        const right = entities.get(tableKey(b.schema, b.table));
        if (!left || !right) continue;

        const columnsOf = (entity, names) => entity.fields.filter((f) => names.includes(f.name));
        const markFk = (entity, names) => columnsOf(entity, names).forEach((f) => (f.fk = true));
        const allPk = (entity, names) => names.every((n) => entity.fields.find((f) => f.name === n)?.pk);
        // Sisi "satu" boleh kosong (`|o`) bila kolom FK di seberangnya boleh NULL.
        const optional = (entity, names) => columnsOf(entity, names).some((f) => !f.notNull && !f.pk);

        let shape;
        let from = a;
        let to = b;
        if (a.relation === '1' && b.relation === '*') {
            markFk(right, b.fields);
            shape = `${optional(right, b.fields) ? '|o' : '||'}--o{`;
            [from, to] = [b, a];
        } else if (a.relation === '*' && b.relation === '1') {
            markFk(left, a.fields);
            shape = `}o--${optional(left, a.fields) ? 'o|' : '||'}`;
        } else if (a.relation === '1' && b.relation === '1') {
            if (!allPk(right, b.fields)) {
                markFk(right, b.fields);
                shape = `${optional(right, b.fields) ? '|o' : '||'}--||`;
                [from, to] = [b, a];
            } else if (!allPk(left, a.fields)) {
                markFk(left, a.fields);
                shape = `||--${optional(left, a.fields) ? 'o|' : '||'}`;
            } else {
                shape = '||--||';
            }
        } else {
            shape = '}o--o{';
        }
        const label = ref.name || `${from.fields.join(', ')} → ${to.fields.join(', ')}`;
        relations.push(`    ${left.id} ${shape} ${right.id} : ${quoted(label)}`);
    }

    const lines = ['erDiagram'];
    for (const entity of entities.values()) {
        lines.push(`    ${entity.id}[${quoted(entity.name)}] {`);
        for (const f of entity.fields) {
            const keys = [f.pk && 'PK', f.fk && 'FK', f.uk && !f.pk && 'UK'].filter(Boolean).join(', ');
            lines.push(`        ${f.shownType} ${f.shownName}${keys ? ` ${keys}` : ''}`);
        }
        lines.push('    }');
    }
    lines.push(...relations);

    return { text: lines.join('\n'), details };
}

function mermaidError(e, kind) {
    const message = String(e?.message ?? e);
    const line = e?.hash?.loc?.first_line ?? Number(message.match(/\bline (\d+)/i)?.[1]);
    // Baris erDiagram hasil konversi tak bermakna bagi penyunting DBML.
    return kind === 'mermaid' && Number.isInteger(line) && line > 0 ? { message, line } : { message };
}

let appliedThemeKey = null;
let queue = Promise.resolve();
let sequence = 0;

function once(load) {
    let pending = null;
    return () =>
        (pending ??= load().catch((e) => {
            pending = null;
            throw Object.assign(new Error(String(e?.message ?? e)), { loadFailed: true });
        }));
}

function createPurifier({ default: createDOMPurify }) {
    const purifier = createDOMPurify(window);
    purifier.addHook('uponSanitizeElement', (node, data) => {
        if (data.tagName === 'style') node.textContent = stripExternalCssUrls(node.textContent);
    });
    purifier.addHook('uponSanitizeAttribute', (node, data) => {
        const name = data.attrName;
        if ((name === 'href' || name === 'xlink:href') && node.nodeName.toLowerCase() !== 'a' && !isFragmentRef(data.attrValue)) {
            data.keepAttr = false;
            return;
        }
        if (name === 'style' || /url\(|image-set/i.test(data.attrValue ?? '')) data.attrValue = stripExternalCssUrls(data.attrValue);
    });

    return (svg, svgId) => {
        const root = purifier.sanitize(svg, { ...PURIFY_CONFIG, RETURN_DOM: true });
        for (const link of root.querySelectorAll('a')) {
            const href = (link.getAttribute('href') ?? link.getAttribute('xlink:href') ?? '').trim();
            if (!isExternalLink(href)) {
                link.replaceWith(...link.childNodes);
                continue;
            }
            link.removeAttribute('xlink:href');
            link.setAttribute('href', href);
            link.setAttribute('target', '_blank');
            link.setAttribute('rel', 'noopener noreferrer');
        }
        for (const style of root.querySelectorAll('style')) {
            try {
                const sheet = new CSSStyleSheet();
                sheet.replaceSync(style.textContent);
                style.textContent = scopedCssText(sheet, svgId);
            } catch {
                style.remove();
            }
        }
        return root.innerHTML;
    };
}

const loadMermaid = once(() => import('mermaid').then((m) => m.default));
const loadDbml = once(() => import('@dbml/parse'));
const loadPurifier = once(() => import('dompurify').then(createPurifier));

const THEME_TOKENS = Object.freeze({
    background: '--dlabsos-panel-bg',
    mainBkg: '--dlabsos-surface-soft',
    primaryColor: '--dlabsos-surface-soft',
    secondaryColor: '--dlabsos-panel-bg-muted',
    tertiaryColor: '--dlabsos-panel-bg',
    primaryTextColor: '--dlabsos-text',
    secondaryTextColor: '--dlabsos-text',
    tertiaryTextColor: '--dlabsos-text',
    textColor: '--dlabsos-text',
    titleColor: '--dlabsos-text',
    primaryBorderColor: '--dlabsos-divider-solid',
    nodeBorder: '--dlabsos-divider-solid',
    lineColor: '--dlabsos-text-muted',
    clusterBkg: '--dlabsos-panel-bg-muted',
    edgeLabelBackground: '--dlabsos-panel-bg',
    attributeBackgroundColorOdd: '--dlabsos-panel-bg',
    attributeBackgroundColorEven: '--dlabsos-panel-bg-muted',
});

// Mermaid (khroma) menolak var()/color-mix/oklch, jadi tiap token diratakan ke hex lewat satu piksel canvas.
function themeVariablesFromTokens(body, dark) {
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 1;
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    if (!ctx) return null;
    const probe = document.createElement('span');
    probe.style.display = 'none';
    body.appendChild(probe);
    try {
        const computed = (token) => {
            if (!getComputedStyle(body).getPropertyValue(token).trim()) throw new Error(`missing ${token}`);
            probe.style.color = `var(${token})`;
            return getComputedStyle(probe).color;
        };
        const backdrop = computed('--dlabsos-panel-bg');
        const flatten = (color) => {
            ctx.fillStyle = dark ? '#1c1c1e' : '#ffffff';
            ctx.fillRect(0, 0, 1, 1);
            ctx.fillStyle = backdrop;
            ctx.fillRect(0, 0, 1, 1);
            ctx.fillStyle = color;
            ctx.fillRect(0, 0, 1, 1);
            const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data;
            return `#${[r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('')}`;
        };
        const vars = { darkMode: dark };
        for (const [name, token] of Object.entries(THEME_TOKENS)) vars[name] = flatten(computed(token));
        return vars;
    } catch {
        return null;
    } finally {
        probe.remove();
    }
}

export const PRINT_FONT_FAMILY = 'system-ui, -apple-system, "Segoe UI", Roboto, "Noto Sans", sans-serif';

/**
 * Konfigurasi `mermaid.initialize` untuk satu render. `print`: tema terang tetap tanpa token workspace, untuk artefak cetak yang
 * dibuka di luar workspace (mode gelap panel tak boleh ikut ke PDF klien).
 */
export function mermaidThemeConfig({ print = false, dark = false, fontFamily = 'sans-serif', themeVariables = null } = {}) {
    const vars = print ? null : themeVariables;
    const font = print ? PRINT_FONT_FAMILY : fontFamily;
    const theme = vars ? 'base' : !print && dark ? 'dark' : 'neutral';
    return {
        ...MERMAID_CONFIG,
        // Tema cetak dikunci dari direktif %%{init}%% di sumber diagram, supaya artefak klien selalu terang.
        secure: print ? [...MERMAID_CONFIG.secure, 'theme', 'darkMode'] : [...MERMAID_CONFIG.secure],
        theme,
        fontFamily: font,
        ...(vars ? { themeVariables: { ...vars, fontFamily: font } } : {}),
    };
}

function applyMermaidConfig(mermaid, print = false) {
    const body = typeof document !== 'undefined' ? document.body : null;
    const dark = body?.dataset?.theme === 'dark';
    const fontFamily = (body && getComputedStyle(body).fontFamily) || 'sans-serif';
    const themeVariables = body && !print ? themeVariablesFromTokens(body, dark) : null;
    const config = mermaidThemeConfig({ print, dark, fontFamily, themeVariables });
    const key = JSON.stringify([config.theme, config.fontFamily, config.themeVariables ?? null]);
    if (key === appliedThemeKey) return;
    mermaid.initialize(config);
    appliedThemeKey = key;
}

const pageToken = Math.random().toString(36).slice(2, 8);

// Mermaid menghapus elemen ber-id `{id}`, `d{id}`, dan `i{id}` di halaman sebelum render, jadi id dijamin belum terpakai.
function renderId(id) {
    const base = `${id ? `d-${String(id).replace(/[^A-Za-z0-9_-]/g, '-')}` : 'dlabsos-diagram'}-${pageToken}`;
    const taken = (candidate) => typeof document !== 'undefined' && ['', 'd', 'i'].some((p) => document.getElementById(`${p}${candidate}`));
    let candidate;
    do candidate = `${base}-${++sequence}`;
    while (taken(candidate));
    return candidate;
}

// Mermaid mengunduh gambar node `@{ img: … }` di DOM sementaranya SEBELUM SVG bisa disaring.
export const hasExternalImage = (source) => /@\{/.test(String(source ?? '')) && /\bimg["']?\s*:/i.test(String(source ?? ''));

const tooLarge = () => ({ error: { code: 'too_large', limit: MAX_TEXT_SIZE, message: `Diagram text exceeds ${MAX_TEXT_SIZE} characters` } });

async function renderNow(kind, source, id, theme) {
    if (!DIAGRAM_KINDS.includes(kind)) return { error: { code: 'unknown_kind', kind: String(kind), message: `Unknown diagram kind: ${kind}` } };
    if (source.length > MAX_TEXT_SIZE) return tooLarge();
    if (kind === 'mermaid' && hasExternalImage(source)) {
        return { error: { code: 'external_image', message: 'Image nodes (@{ img: … }) are not allowed' } };
    }

    let text = source;
    let details = null;
    if (kind === 'dbml') {
        const converted = dbmlToMermaid(await loadDbml(), source);
        if (converted.error) return converted;
        ({ text, details } = converted);
        if (text.length > MAX_TEXT_SIZE) return tooLarge();
    }

    const mermaid = await loadMermaid();
    applyMermaidConfig(mermaid, theme === 'print');
    const svgId = renderId(id);
    let svg;
    try {
        await mermaid.parse(text);
        ({ svg } = await mermaid.render(svgId, text));
    } catch (e) {
        return { error: mermaidError(e, kind) };
    }

    const purify = await loadPurifier();
    const clean = purify(svg, svgId);
    return details ? { svg: clean, details } : { svg: clean };
}

/** Penyaring SVG yang sama dengan `renderDiagramSvg`, untuk SVG yang sudah ada (mis. pra-render ekspor). */
export const sanitizeDiagramSvg = async (svg, svgId) => (await loadPurifier())(String(svg ?? ''), svgId);

/**
 * Diagram → SVG tersaring; panggilan diantrekan karena konfigurasi dan render mermaid berlaku untuk seluruh halaman.
 *
 * @param {{kind: 'mermaid'|'dbml', source: string, id?: string, theme?: 'workspace'|'print'}} input `id` jadi awalan id SVG (`d-{id}-{n}`);
 *   `theme: 'print'` memakai tema terang tetap (ekspor), bawaannya mengikuti tema workspace
 * @returns {Promise<{svg: string, details?: object} | {error: {message: string, line?: number, column?: number, code?: string}}>}
 */
export function renderDiagramSvg({ kind, source, id, theme = 'workspace' } = {}) {
    const job = queue.then(() =>
        renderNow(kind, String(source ?? ''), id, theme).catch((e) =>
            e?.loadFailed ? { error: { code: 'load_failed', message: e.message } } : { error: { message: String(e?.message ?? e) } },
        ),
    );
    queue = job;
    return job;
}
