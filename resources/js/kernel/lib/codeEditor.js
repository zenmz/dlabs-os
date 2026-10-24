// Bagian murni CodeEditor: pemetaan diagnostics, tokenizer stream mermaid/dbml, dan sumber completions; tanpa DOM agar bisa diuji di node --test.
import { findClusterBreak } from '@codemirror/state';
import { insertCompletionText, pickedCompletion } from '@codemirror/autocomplete';

export const SEVERITIES = Object.freeze(['error', 'warning', 'info']);

const toInt = (n) => (Number.isFinite(Number(n)) && n !== null && n !== '' ? Math.trunc(Number(n)) : null);

const clamp = (n, lo, hi) => Math.min(Math.max(n, lo), hi);

/** CodeMirror memecah baris pada \r\n, \r, dan \n lalu menyimpannya sebagai \n; pembanding nilai luar wajib dinormalkan sama agar CRLF tak terbaca sebagai perubahan. */
export const normalizeEol = (text) => String(text ?? '').replace(/\r\n?/g, '\n');

const isHigh = (code) => code >= 0xd800 && code <= 0xdbff;
const isLow = (code) => code >= 0xdc00 && code <= 0xdfff;

// Kolom dihitung dalam unit UTF-16, jadi bisa jatuh di antara pasangan surrogate; offset digeser agar tak membelah karakter.
function snap(text, off, forward) {
    if (off <= 0 || off >= text.length || !isLow(text.charCodeAt(off)) || !isHigh(text.charCodeAt(off - 1))) return off;
    return forward ? off + 1 : off - 1;
}

/**
 * Baris/kolom 1-based → offset dokumen; di luar dokumen dijepit ke tepi terdekat.
 *
 * @param {{lines: number, line: (n: number) => {from: number, to: number, text?: string}}} doc `Text` CodeMirror atau yang setara
 * @returns {number|null} null bila `line` bukan angka
 */
export function positionOf(doc, line, column) {
    const n = toInt(line);
    if (n === null) return null;
    const ln = doc.line(clamp(n, 1, doc.lines));
    const col = toInt(column);
    if (col === null) return ln.from;
    const off = clamp(col - 1, 0, ln.to - ln.from);
    return ln.from + (typeof ln.text === 'string' ? snap(ln.text, off, false) : off);
}

function endOf(doc, line, column) {
    const ln = doc.line(clamp(toInt(line), 1, doc.lines));
    const off = clamp(toInt(column) - 1, 0, ln.to - ln.from);
    return ln.from + (typeof ln.text === 'string' ? snap(ln.text, off, true) : off);
}

/**
 * Item `{line, column?, endLine?, endColumn?, severity, message}` → diagnostic CodeMirror `{from, to, severity, message}` terurut.
 * Kolom 1-based dalam unit UTF-16, `endColumn` eksklusif. Tanpa kolom: seluruh baris. Hanya kolom awal: satu karakter (grapheme utuh).
 * Item tanpa `line` dibuang karena tak punya tempat di editor.
 */
export function mapDiagnostics(doc, items) {
    if (!Array.isArray(items)) return [];
    const out = [];
    items.forEach((item, index) => {
        if (!item || typeof item !== 'object') return;
        const from = positionOf(doc, item.line, item.column);
        if (from === null) return;
        const ln = doc.line(clamp(toInt(item.line), 1, doc.lines));
        let to;
        if (toInt(item.endLine) !== null || toInt(item.endColumn) !== null) {
            const endLine = toInt(item.endLine) ?? toInt(item.line);
            to = toInt(item.endColumn) === null ? doc.line(clamp(endLine, 1, doc.lines)).to : endOf(doc, endLine, item.endColumn);
        } else {
            to = toInt(item.column) === null || from >= ln.to ? ln.to : ln.from + findClusterBreak(ln.text, from - ln.from);
        }
        const severity = SEVERITIES.includes(item.severity) ? item.severity : 'error';
        const mapped = { from, to: Math.max(to, from), severity, message: String(item.message ?? '') };
        if (item.source) mapped.source = String(item.source);
        out.push({ mapped, index });
    });
    // Urut stabil per posisi; urutan asal jadi penentu terakhir agar galat bertumpuk tak bertukar tempat tiap render.
    out.sort((a, b) => a.mapped.from - b.mapped.from || a.mapped.to - b.mapped.to || a.index - b.index);
    return out.map((o) => o.mapped);
}

const MERMAID_DIAGRAMS = new Set([
    'graph', 'flowchart', 'sequenceDiagram', 'classDiagram', 'classDiagram-v2', 'stateDiagram', 'stateDiagram-v2', 'erDiagram',
    'gantt', 'pie', 'journey', 'gitGraph', 'mindmap', 'timeline', 'quadrantChart', 'requirementDiagram', 'C4Context',
    'C4Container', 'C4Component', 'C4Dynamic', 'C4Deployment', 'sankey-beta', 'xychart-beta', 'block-beta', 'packet-beta',
    'kanban', 'architecture-beta', 'radar-beta', 'treemap-beta', 'zenuml',
]);

const MERMAID_KEYWORDS = new Set([
    'subgraph', 'end', 'direction', 'participant', 'actor', 'as', 'note', 'over', 'left', 'right', 'of', 'loop', 'alt', 'else',
    'opt', 'par', 'and', 'critical', 'break', 'rect', 'activate', 'deactivate', 'autonumber', 'box', 'class', 'classDef', 'style',
    'linkStyle', 'click', 'call', 'href', 'title', 'section', 'state', 'accTitle', 'accDescr', 'dateFormat', 'axisFormat',
    'excludes', 'includes', 'todayMarker', 'commit', 'branch', 'checkout', 'merge', 'cherry-pick', 'showData', 'namespace',
    'link', 'links', 'properties', 'create', 'destroy',
]);

const MERMAID_DIRECTIONS = new Set(['TB', 'TD', 'BT', 'RL', 'LR']);

const ER_CARDINALITY = /^(?:\|o|\|\||\}o|\}\|)(?:--|\.\.)(?:o\||\|\||o\{|\|\{)/;
const MERMAID_ARROW = /^(?:<{1,2}|[xo](?=[-=.]))?(?:-{2,}|={2,}|-\.+-|~{3,}|-(?=[>x)]))(?:>{1,2}|\)|[xo](?!\w))?/;

function readQuoted(stream, quote) {
    let escaped = false;
    let ch;
    while ((ch = stream.next()) != null) {
        if (ch === quote && !escaped) return true;
        escaped = !escaped && ch === '\\';
    }
    return false;
}

export const mermaidStreamParser = Object.freeze({
    name: 'mermaid',
    startState: () => ({ directive: false }),
    copyState: (s) => ({ ...s }),
    token(stream, state) {
        if (state.directive) {
            if (stream.skipTo('}%%')) {
                stream.match('}%%');
                state.directive = false;
            } else {
                stream.skipToEnd();
            }
            return 'meta';
        }
        if (stream.eatSpace()) return null;
        if (stream.sol() && stream.match(/^---\s*$/)) return 'meta';
        if (stream.match('%%{')) {
            state.directive = true;
            return 'meta';
        }
        if (stream.match('%%')) {
            stream.skipToEnd();
            return 'comment';
        }
        const ch = stream.peek();
        if (ch === '"') {
            stream.next();
            readQuoted(stream, '"');
            return 'string';
        }
        if (stream.match(ER_CARDINALITY) || stream.match(MERMAID_ARROW)) return 'operator';
        if (stream.match(':::')) return 'operator';
        if (stream.match(/^#[0-9a-fA-F]{3,8}\b/)) return 'atom';
        if (stream.match(/^\d+(?:\.\d+)?/)) return 'number';
        if (stream.match(/^[[\](){}]/)) return 'bracket';
        const word = stream.match(/^[A-Za-z_][\w]*(?:-[A-Za-z]\w*)*/);
        if (word) {
            const w = word[0];
            if (MERMAID_DIAGRAMS.has(w) || MERMAID_KEYWORDS.has(w)) return 'keyword';
            if (MERMAID_DIRECTIONS.has(w)) return 'atom';
            return 'variableName';
        }
        stream.next();
        return null;
    },
    languageData: { commentTokens: { line: '%%' } },
});

const DBML_TOP = new Set(['table', 'tablegroup', 'tablepartial', 'ref', 'enum', 'project', 'note', 'as', 'records']);
const DBML_BODY = new Set(['indexes', 'note', 'ref']);
const DBML_SETTINGS = new Set([
    'pk', 'primary', 'key', 'increment', 'unique', 'not', 'null', 'default', 'note', 'ref', 'name', 'type', 'delete', 'update',
    'cascade', 'restrict', 'set', 'no', 'action', 'headercolor', 'color',
]);

function dbmlComment(stream, state) {
    if (stream.skipTo('*/')) {
        stream.match('*/');
        state.comment = false;
    } else {
        stream.skipToEnd();
    }
    return 'comment';
}

function dbmlTripleString(stream, state) {
    if (stream.skipTo("'''")) {
        stream.match("'''");
        state.tripleString = false;
    } else {
        stream.skipToEnd();
    }
    return 'string';
}

export const dbmlStreamParser = Object.freeze({
    name: 'dbml',
    // Kedalaman disimpan sebagai angka, bukan tumpukan: state disalin per baris, jadi tumpukan yang tumbuh per `{` membuat memori kuadratik.
    startState: () => ({ comment: false, tripleString: false, depth: 0, outer: null, pending: null, settings: 0, lineWord: 0 }),
    copyState: (s) => ({ ...s }),
    token(stream, state) {
        if (state.comment) return dbmlComment(stream, state);
        if (state.tripleString) return dbmlTripleString(stream, state);
        if (stream.sol()) state.lineWord = 0;
        if (stream.eatSpace()) return null;
        if (stream.match('//')) {
            stream.skipToEnd();
            return 'comment';
        }
        if (stream.match('/*')) {
            state.comment = true;
            return dbmlComment(stream, state);
        }
        if (stream.match("'''")) {
            state.tripleString = true;
            return dbmlTripleString(stream, state);
        }
        const block = state.depth === 1 ? state.outer : 'block';
        const column = state.depth === 1 && state.settings === 0;
        const ch = stream.peek();
        if (ch === '"' || ch === "'") {
            stream.next();
            readQuoted(stream, ch);
            if (column && ch === '"') state.lineWord++;
            return 'string';
        }
        if (ch === '`') {
            stream.next();
            stream.skipTo('`') ? stream.next() : stream.skipToEnd();
            return 'meta';
        }
        if (ch === '[') {
            stream.next();
            state.settings++;
            return 'bracket';
        }
        if (ch === ']') {
            stream.next();
            state.settings = Math.max(0, state.settings - 1);
            return 'bracket';
        }
        if (ch === '{') {
            stream.next();
            state.depth++;
            if (state.depth === 1) state.outer = state.pending ?? 'block';
            state.pending = null;
            return 'bracket';
        }
        if (ch === '}') {
            stream.next();
            state.depth = Math.max(0, state.depth - 1);
            return 'bracket';
        }
        if (ch === '(' || ch === ')') {
            stream.next();
            return 'bracket';
        }
        if (stream.match(/^#[0-9a-fA-F]{3,8}\b/)) return 'atom';
        if (stream.match(/^-?\d+(?:\.\d+)?/)) return 'number';
        if (stream.match(/^(?:<>|[<>\-~])/)) return 'operator';
        const word = stream.match(/^[A-Za-z_]\w*/);
        if (word) {
            const lower = word[0].toLowerCase();
            if (state.settings > 0) {
                if (lower === 'true' || lower === 'false') return 'atom';
                return DBML_SETTINGS.has(lower) ? 'keyword' : 'variableName';
            }
            if (state.depth === 0) {
                if (DBML_TOP.has(lower)) {
                    if (lower !== 'as') state.pending = lower;
                    return 'keyword';
                }
                return 'variableName';
            }
            if (column && (block === 'table' || block === 'tablepartial' || block === 'enum')) {
                const position = state.lineWord++;
                if (position === 0) return DBML_BODY.has(lower) ? 'keyword' : 'propertyName';
                if (position === 1 && block !== 'enum') return 'typeName';
                return 'variableName';
            }
            return DBML_BODY.has(lower) ? 'keyword' : 'variableName';
        }
        stream.next();
        return ch === ':' || ch === ',' || ch === '.' ? 'punctuation' : null;
    },
    languageData: { commentTokens: { line: '//', block: { open: '/*', close: '*/' } } },
});

const TRIGGER_LOOKBACK = 500;
const DEFAULT_DEBOUNCE_MS = 120;
const MIN_DEBOUNCE_MS = 50;
const MAX_DEBOUNCE_MS = 2000;
const MAX_OPTIONS = 200;
const MAX_TEXT = 200;

const escapeRegExp = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

/**
 * Pemicu completions → RegExp yang berlabuh di akhir teks sebelum kursor; null bila tak valid.
 * RegExp selalu dibungkus `(?:…)$` agar alternasi ikut berlabuh. String = awalan literal, query = karakter non-spasi sesudahnya.
 */
export function compileTrigger(trigger) {
    if (trigger instanceof RegExp) {
        // Flag g/y membuat exec() bergantung pada lastIndex sisa panggilan sebelumnya.
        const flags = trigger.flags.replace(/[gy]/g, '');
        return new RegExp(`(?:${trigger.source})$`, flags);
    }
    if (typeof trigger === 'string' && trigger !== '') return new RegExp(`${escapeRegExp(trigger)}(\\S*)$`);
    return null;
}

/** Cocokkan pemicu pada teks sebelum kursor → `{ from, query }` (from = indeks awal teks pemicu; query = grup pertama yang terisi, atau seluruh cocokan). */
export function matchTrigger(before, re) {
    if (!re) return null;
    const m = re.exec(String(before ?? ''));
    if (!m) return null;
    return { from: m.index, query: m.slice(1).find((g) => g !== undefined) ?? m[0] };
}

const kindClass = (kind) =>
    String(kind ?? '')
        .split(/\s+/)
        .filter((k) => /^[A-Za-z][\w-]*$/.test(k))
        .join(' ');

// Karakter kontrol dan penimpa arah bidi dibuang agar label tak bisa menyamarkan urutan teks yang tampil.
const UNSAFE_TEXT = /[\p{Cc}\u202A-\u202E\u2066-\u2069]/gu;

export function cleanText(value) {
    const text = String(value ?? '').replace(UNSAFE_TEXT, '');
    if (text.length <= MAX_TEXT) return text;
    const cut = text.slice(0, MAX_TEXT);
    return isHigh(cut.charCodeAt(cut.length - 1)) ? cut.slice(0, -1) : cut;
}

const CLOSERS = /^[)\]}>"'`]+$/;

/** Panjang penutup sesudah kursor yang ikut ditelan: awalan terpanjang `after` yang hanya berisi penutup dan menjadi akhiran `insert`. */
export function closerOverlap(insert, after) {
    for (let n = Math.min(after.length, insert.length); n > 0; n--) {
        const s = after.slice(0, n);
        if (CLOSERS.test(s) && insert.endsWith(s)) return n;
    }
    return 0;
}

/** `apply` yang menelan penutup otomatis (closeBrackets) sesudah kursor bila `insert` sudah memuat penutup yang sama. */
export function swallowingApply(insert) {
    return (view, completion, from, to) => {
        const k = closerOverlap(insert, view.state.sliceDoc(to, to + insert.length));
        view.dispatch({ ...insertCompletionText(view.state, insert, from, to + k), annotations: pickedCompletion.of(completion) });
    };
}

/**
 * Hasil sumber `[{label, detail?, insert, kind?}]` → opsi CodeMirror `{label, detail?, apply, type?}` (maks. 200 item).
 * Item tanpa label dibuang; `insert` kosong jatuh ke label; `kind` disaring jadi nama kelas aman karena dipakai di `cm-completionIcon-*`.
 */
export function toCompletionOptions(items) {
    if (!Array.isArray(items)) return [];
    const out = [];
    for (const item of items) {
        if (out.length >= MAX_OPTIONS) break;
        if (!item || typeof item !== 'object') continue;
        const label = item.label == null ? '' : cleanText(item.label);
        if (!label) continue;
        const insert = item.insert == null || item.insert === '' ? label : String(item.insert);
        const option = { label, apply: swallowingApply(insert) };
        const detail = item.detail == null ? '' : cleanText(item.detail);
        if (detail) option.detail = detail;
        const type = kindClass(item.kind);
        if (type) option.type = type;
        out.push(option);
    }
    return out;
}

export function completionDebounce(config) {
    const n = Number(config?.debounceMs);
    return Number.isFinite(n) && n >= 0 ? clamp(n, MIN_DEBOUNCE_MS, MAX_DEBOUNCE_MS) : DEFAULT_DEBOUNCE_MS;
}

function wait(ms, signal) {
    return new Promise((resolve) => {
        if (signal.aborted) return resolve();
        const id = setTimeout(done, ms);
        function done() {
            clearTimeout(id);
            signal.removeEventListener('abort', done);
            resolve();
        }
        signal.addEventListener('abort', done);
    });
}

/**
 * Pelari kueri "hanya yang terbaru": tiap `run` membatalkan kueri sebelumnya lewat AbortController.
 * Hasil `null` = basi, dibatalkan, atau sumber gagal; galat sumber ditelan agar editor tetap hidup.
 */
export function createQueryRunner() {
    let active = null;
    const cancel = () => {
        active?.abort();
        active = null;
    };
    async function run(source, query, { debounceMs = 0, signal } = {}) {
        cancel();
        const controller = new AbortController();
        active = controller;
        const abort = () => controller.abort();
        if (signal?.aborted) abort();
        signal?.addEventListener('abort', abort);
        try {
            if (debounceMs > 0) await wait(debounceMs, controller.signal);
            if (controller.signal.aborted) return null;
            // Sumber yang mengabaikan signal tak boleh menahan kueri; pembatalan langsung menyelesaikan dengan null.
            const aborted = new Promise((resolve) => controller.signal.addEventListener('abort', () => resolve(null), { once: true }));
            const items = await Promise.race([source(query, { signal: controller.signal }), aborted]);
            return controller.signal.aborted ? null : items;
        } catch {
            return null;
        } finally {
            signal?.removeEventListener('abort', abort);
            if (active === controller) active = null;
        }
    }
    return { run, cancel };
}

/**
 * CompletionSource CodeMirror di atas konfigurasi `completions` yang dibaca ulang tiap kueri, jadi prop baru tak perlu reconfigure.
 * `filter: false` karena rentang mencakup teks pemicu; penyaringan & urutan jadi tanggung jawab `source`.
 */
export function createCompletionSource(getConfig, runner = createQueryRunner()) {
    let compiled = { trigger: undefined, re: null };
    return async (context) => {
        const config = getConfig();
        if (!config || typeof config !== 'object' || typeof config.source !== 'function') return null;
        if (compiled.trigger !== config.trigger) compiled = { trigger: config.trigger, re: compileTrigger(config.trigger) };
        const line = context.state.doc.lineAt(context.pos);
        const start = Math.max(line.from, context.pos - TRIGGER_LOOKBACK);
        const hit = matchTrigger(context.state.sliceDoc(start, context.pos), compiled.re);
        if (!hit) {
            runner.cancel();
            return null;
        }
        const stale = new AbortController();
        context.addEventListener?.('abort', () => stale.abort(), { onDocChange: true });
        const items = await runner.run(config.source, hit.query, { debounceMs: completionDebounce(config), signal: stale.signal });
        if (items === null || context.aborted) return null;
        const options = toCompletionOptions(items);
        if (!options.length) return null;
        return { from: start + hit.from, to: context.pos, options, filter: false };
    };
}
