import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
export const REPO_ROOT = path.resolve(__dirname, '../..');
export const DEFAULT_PACKAGES_PATH = path.join(__dirname, 'packages.json');
export const DEFAULT_ALLOWLIST_PATH = path.join(
    REPO_ROOT,
    'docs/10-planning/50-rust-desktop/48-parity-sync/allowlist.json',
);

export const MANIFEST_KEYS = [
    'name',
    'version',
    'description',
    'icon',
    'category',
    'role',
    'storefront',
    'settings',
    'i18n',
    'width',
    'height',
    'windows',
    'surfaces',
];

function gitExec(cwd, args, opts = {}) {
    return execFileSync('git', args, {
        cwd,
        encoding: opts.encoding ?? 'utf8',
        input: opts.input,
        maxBuffer: 32 * 1024 * 1024,
    });
}

function gitShowOptional(repoDir, refSpec) {
    try {
        return execFileSync('git', ['show', refSpec], {
            cwd: repoDir,
            encoding: 'utf8',
            stdio: ['pipe', 'pipe', 'pipe'],
            maxBuffer: 32 * 1024 * 1024,
        });
    } catch {
        return null;
    }
}

export function normalizeRoutePath(raw) {
    let p = String(raw || '').trim();
    if (!p.startsWith('/')) p = `/${p}`;
    p = p.replace(/\/+/g, '/');
    if (p.length > 1 && p.endsWith('/')) p = p.slice(0, -1);
    p = p.replace(/\{[^}]+\}/g, ':x').replace(/:[A-Za-z_][A-Za-z0-9_]*/g, ':x');
    return p || '/';
}

export function stripRoutePrefix(routePath, prefix) {
    const p = normalizeRoutePath(routePath);
    if (!prefix) return p;
    const normPrefix = normalizeRoutePath(prefix);
    if (normPrefix === '/') return p;
    if (p === normPrefix) return '/';
    if (p.startsWith(`${normPrefix}/`)) return p.slice(normPrefix.length) || '/';
    return p;
}

function joinUrlParts(...parts) {
    const cleaned = parts
        .filter((x) => x !== undefined && x !== null && String(x).trim() !== '')
        .map((x) => String(x).trim());
    if (cleaned.length === 0) return '/';
    return normalizeRoutePath(`/${cleaned.join('/')}`);
}

function tokenizePhp(src) {
    const tokens = [];
    let i = 0;
    const n = src.length;
    while (i < n) {
        const c = src[i];
        if (/\s/.test(c)) {
            i++;
            continue;
        }
        if (c === '/' && src[i + 1] === '/') {
            while (i < n && src[i] !== '\n') i++;
            continue;
        }
        if (c === '#') {
            while (i < n && src[i] !== '\n') i++;
            continue;
        }
        if (c === '/' && src[i + 1] === '*') {
            i += 2;
            while (i < n && !(src[i] === '*' && src[i + 1] === '/')) i++;
            i += 2;
            continue;
        }
        if (c === "'" || c === '"') {
            const q = c;
            let val = '';
            i++;
            while (i < n && src[i] !== q) {
                if (src[i] === '\\' && i + 1 < n) {
                    val += src[i + 1];
                    i += 2;
                } else {
                    val += src[i];
                    i++;
                }
            }
            i++;
            tokens.push({ type: 'str', value: val });
            continue;
        }
        if (c === '-' && src[i + 1] === '>') {
            tokens.push({ type: 'op', value: '->' });
            i += 2;
            continue;
        }
        if (c === ':' && src[i + 1] === ':') {
            tokens.push({ type: 'op', value: '::' });
            i += 2;
            continue;
        }
        if (c === '=' && src[i + 1] === '>') {
            tokens.push({ type: 'op', value: '=>' });
            i += 2;
            continue;
        }
        if ('(){}[],;'.includes(c)) {
            tokens.push({ type: 'punc', value: c });
            i++;
            continue;
        }
        if (/[A-Za-z_$]/.test(c)) {
            let id = c;
            i++;
            while (i < n && /[A-Za-z0-9_]/.test(src[i])) id += src[i++];
            tokens.push({ type: 'id', value: id });
            continue;
        }
        tokens.push({ type: 'other', value: c });
        i++;
    }
    return tokens;
}

function readBalancedParen(tokens, openIdx) {
    let depth = 0;
    let i = openIdx;
    while (i < tokens.length) {
        const t = tokens[i];
        if (t.type === 'punc' && t.value === '(') depth++;
        else if (t.type === 'punc' && t.value === ')') {
            depth--;
            if (depth === 0) return i;
        }
        i++;
    }
    return tokens.length - 1;
}

function splitTopLevelArgs(tokens, start, end) {
    const args = [];
    let cur = [];
    let pDepth = 0;
    let bDepth = 0;
    for (let i = start; i <= end; i++) {
        const t = tokens[i];
        if (t.type === 'punc') {
            if (t.value === '(') pDepth++;
            else if (t.value === ')') pDepth--;
            else if (t.value === '[') bDepth++;
            else if (t.value === ']') bDepth--;
            else if (t.value === ',' && pDepth === 0 && bDepth === 0) {
                args.push(cur);
                cur = [];
                continue;
            }
        }
        cur.push(t);
    }
    if (cur.length > 0) args.push(cur);
    return args;
}

export function parsePhpRoutes(source, stripPrefix = '') {
    const tokens = tokenizePhp(source);
    const routes = [];
    const seen = new Set();
    let braceDepth = 0;
    const prefixStack = [];
    let pendingPrefix = null;

    for (let i = 0; i < tokens.length; i++) {
        const t = tokens[i];
        if (t.type === 'punc' && t.value === '{') {
            braceDepth++;
            if (pendingPrefix !== null) {
                prefixStack.push({ depth: braceDepth, prefix: pendingPrefix });
                pendingPrefix = null;
            }
            continue;
        }
        if (t.type === 'punc' && t.value === '}') {
            while (prefixStack.length > 0 && prefixStack[prefixStack.length - 1].depth === braceDepth) {
                prefixStack.pop();
            }
            braceDepth--;
            continue;
        }
        if (t.type === 'punc' && t.value === ';') {
            pendingPrefix = null;
            continue;
        }

        const isPrefixCall =
            (t.type === 'id' && t.value === 'Route' && tokens[i + 1]?.value === '::' && tokens[i + 2]?.value === 'prefix') ||
            (t.type === 'op' && t.value === '->' && tokens[i + 1]?.value === 'prefix');

        if (isPrefixCall) {
            const pIdx = t.value === 'Route' ? i + 3 : i + 2;
            if (tokens[pIdx]?.value === '(') {
                const closeIdx = readBalancedParen(tokens, pIdx);
                const args = splitTopLevelArgs(tokens, pIdx + 1, closeIdx - 1);
                const firstStr = args[0]?.find((x) => x.type === 'str')?.value;
                if (firstStr !== undefined) {
                    pendingPrefix = pendingPrefix ? `${pendingPrefix}/${firstStr}` : firstStr;
                }
                i = closeIdx;
                continue;
            }
        }

        if (t.type === 'id' && t.value === 'Route' && tokens[i + 1]?.value === '::' && tokens[i + 2]?.type === 'id') {
            const method = tokens[i + 2].value.toLowerCase();
            if (tokens[i + 3]?.value !== '(') continue;
            const closeIdx = readBalancedParen(tokens, i + 3);
            const args = splitTopLevelArgs(tokens, i + 4, closeIdx - 1);

            if (method === 'group') {
                const firstArg = args[0] || [];
                const prefixKeyIdx = firstArg.findIndex((x) => x.type === 'str' && x.value === 'prefix');
                if (prefixKeyIdx !== -1) {
                    const arrow = firstArg[prefixKeyIdx + 1];
                    const val = firstArg[prefixKeyIdx + 2];
                    if (arrow?.value === '=>' && val?.type === 'str') {
                        pendingPrefix = val.value;
                    }
                }
                i = closeIdx;
                continue;
            }

            let methods = [];
            let pathArg = null;
            if (['get', 'post', 'put', 'patch', 'delete', 'options', 'any'].includes(method)) {
                methods = [method.toUpperCase()];
                pathArg = args[0];
            } else if (method === 'match') {
                const mArg = args[0] || [];
                methods = mArg.filter((x) => x.type === 'str').map((x) => x.value.toUpperCase());
                pathArg = args[1];
            }

            const routePath = pathArg?.find((x) => x.type === 'str')?.value;
            if (methods.length > 0 && routePath !== undefined) {
                const fullPath = joinUrlParts(...prefixStack.map((f) => f.prefix), routePath);
                const normalized = stripRoutePrefix(fullPath, stripPrefix);
                for (const m of methods) {
                    const key = `${m} ${normalized}`;
                    if (!seen.has(key)) {
                        seen.add(key);
                        routes.push({ method: m, path: normalized, fullPath });
                    }
                }
            }
            i = closeIdx;
        }
    }
    return routes;
}

function tokenizeRust(src) {
    const tokens = [];
    let i = 0;
    const n = src.length;
    while (i < n) {
        const c = src[i];
        if (/\s/.test(c)) {
            i++;
            continue;
        }
        if (c === '/' && src[i + 1] === '/') {
            while (i < n && src[i] !== '\n') i++;
            continue;
        }
        if (c === '/' && src[i + 1] === '*') {
            let depth = 1;
            i += 2;
            while (i < n && depth > 0) {
                if (src[i] === '/' && src[i + 1] === '*') {
                    depth++;
                    i += 2;
                } else if (src[i] === '*' && src[i + 1] === '/') {
                    depth--;
                    i += 2;
                } else {
                    i++;
                }
            }
            continue;
        }
        if (c === 'r' && (src[i + 1] === '#' || src[i + 1] === '"')) {
            let hashes = 0;
            let j = i + 1;
            while (src[j] === '#') {
                hashes++;
                j++;
            }
            if (src[j] === '"') {
                j++;
                const closing = `"${'#'.repeat(hashes)}`;
                const end = src.indexOf(closing, j);
                if (end !== -1) {
                    tokens.push({ type: 'str', value: src.slice(j, end) });
                    i = end + closing.length;
                    continue;
                }
            }
        }
        if (c === '"') {
            let val = '';
            i++;
            while (i < n && src[i] !== '"') {
                if (src[i] === '\\' && i + 1 < n) {
                    val += src[i + 1];
                    i += 2;
                } else {
                    val += src[i];
                    i++;
                }
            }
            i++;
            tokens.push({ type: 'str', value: val });
            continue;
        }
        if (c === ':' && src[i + 1] === ':') {
            tokens.push({ type: 'op', value: '::' });
            i += 2;
            continue;
        }
        if ('(){}[],;!.'.includes(c)) {
            tokens.push({ type: 'punc', value: c });
            i++;
            continue;
        }
        if (/[A-Za-z_]/.test(c)) {
            let id = c;
            i++;
            while (i < n && /[A-Za-z0-9_]/.test(src[i])) id += src[i++];
            tokens.push({ type: 'id', value: id });
            continue;
        }
        tokens.push({ type: 'other', value: c });
        i++;
    }
    return tokens;
}

function evalRustPathExpr(exprTokens) {
    if (!exprTokens || exprTokens.length === 0) return null;
    if (exprTokens.length === 1 && exprTokens[0].type === 'str') {
        return exprTokens[0].value;
    }
    if (
        exprTokens[0]?.type === 'id' &&
        exprTokens[0].value === 'concat' &&
        exprTokens[1]?.value === '!' &&
        exprTokens[2]?.value === '('
    ) {
        const close = readBalancedParen(exprTokens, 2);
        const inner = splitTopLevelArgs(exprTokens, 3, close - 1);
        let out = '';
        for (const part of inner) {
            const evaluated = evalRustPathExpr(part);
            if (evaluated === null) return null;
            out += evaluated;
        }
        return out;
    }
    return null;
}

export function parseRustRoutes(source, { corePrefix = null } = {}) {
    const tokens = tokenizeRust(source);
    const routes = [];
    const seen = new Set();

    function addRoute(method, rawPath) {
        if (!rawPath || !rawPath.startsWith('/')) return;
        const normFull = normalizeRoutePath(rawPath);
        if (corePrefix) {
            const normCorePrefix = normalizeRoutePath(corePrefix);
            if (normFull !== normCorePrefix && !normFull.startsWith(`${normCorePrefix}/`)) {
                return;
            }
        }
        const pathOut = corePrefix ? stripRoutePrefix(normFull, corePrefix) : normFull;
        const m = method.toUpperCase();
        const key = `${m} ${pathOut}`;
        if (!seen.has(key)) {
            seen.add(key);
            routes.push({ method: m, path: pathOut, fullPath: normFull });
        }
    }

    for (let i = 0; i < tokens.length; i++) {
        const t = tokens[i];
        // Skip macro_rules! definitions so macro bodies are not parsed as calls.
        if (t.type === 'id' && t.value === 'macro_rules' && tokens[i + 1]?.value === '!') {
            let j = i + 2;
            while (j < tokens.length && tokens[j].value !== '{') j++;
            let depth = 0;
            while (j < tokens.length) {
                if (tokens[j].value === '{') depth++;
                else if (tokens[j].value === '}') {
                    depth--;
                    if (depth === 0) break;
                }
                j++;
            }
            i = j;
            continue;
        }

        // add_route!(r, get, "/path", handler);
        if (t.type === 'id' && t.value === 'add_route' && tokens[i + 1]?.value === '!' && tokens[i + 2]?.value === '(') {
            const closeIdx = readBalancedParen(tokens, i + 2);
            const args = splitTopLevelArgs(tokens, i + 3, closeIdx - 1);
            if (args.length >= 3) {
                const methodTok = args[1]?.[0];
                const pathVal = evalRustPathExpr(args[2]);
                if (methodTok?.type === 'id' && pathVal) {
                    addRoute(methodTok.value, pathVal);
                }
            }
            i = closeIdx;
            continue;
        }

        // r.get("/path", handler) or .route("/path", get(h).post(h2))
        if (t.type === 'punc' && t.value === '.' && tokens[i + 1]?.type === 'id' && tokens[i + 2]?.value === '(') {
            const methodName = tokens[i + 1].value;
            const closeIdx = readBalancedParen(tokens, i + 2);
            const args = splitTopLevelArgs(tokens, i + 3, closeIdx - 1);

            if (['get', 'post', 'put', 'patch', 'delete'].includes(methodName) && args.length >= 2) {
                const pathVal = evalRustPathExpr(args[0]);
                if (pathVal) addRoute(methodName, pathVal);
                i = closeIdx;
                continue;
            }

            if (methodName === 'route' && args.length >= 2) {
                const pathVal = evalRustPathExpr(args[0]);
                if (pathVal) {
                    const handlerTokens = args[1];
                    for (let k = 0; k < handlerTokens.length; k++) {
                        const ht = handlerTokens[k];
                        if (
                            ht.type === 'id' &&
                            ['get', 'post', 'put', 'patch', 'delete', 'any'].includes(ht.value) &&
                            handlerTokens[k + 1]?.value === '('
                        ) {
                            const prev = handlerTokens[k - 1];
                            if (!prev || prev.value === '.' || prev.value === '::') {
                                addRoute(ht.value, pathVal);
                            }
                        }
                    }
                }
                i = closeIdx;
                continue;
            }
        }
    }

    return routes;
}

function stripRustComments(src) {
    let out = '';
    let i = 0;
    const n = src.length;
    while (i < n) {
        const c = src[i];
        if (c === '/' && src[i + 1] === '/') {
            while (i < n && src[i] !== '\n') i++;
            continue;
        }
        if (c === '/' && src[i + 1] === '*') {
            let depth = 1;
            i += 2;
            while (i < n && depth > 0) {
                if (src[i] === '/' && src[i + 1] === '*') {
                    depth++;
                    i += 2;
                } else if (src[i] === '*' && src[i + 1] === '/') {
                    depth--;
                    i += 2;
                } else {
                    i++;
                }
            }
            continue;
        }
        if (c === '"') {
            out += c;
            i++;
            while (i < n && src[i] !== '"') {
                if (src[i] === '\\' && i + 1 < n) {
                    out += src[i] + src[i + 1];
                    i += 2;
                } else {
                    out += src[i++];
                }
            }
            if (i < n) out += src[i++];
            continue;
        }
        out += c;
        i++;
    }
    return out;
}

function findMatchingBrace(src, openIdx) {
    let depth = 0;
    let i = openIdx;
    const n = src.length;
    while (i < n) {
        const c = src[i];
        if (c === '"') {
            i++;
            while (i < n && src[i] !== '"') {
                if (src[i] === '\\') i += 2;
                else i++;
            }
            i++;
            continue;
        }
        if (c === '/' && src[i + 1] === '/') {
            while (i < n && src[i] !== '\n') i++;
            continue;
        }
        if (c === '/' && src[i + 1] === '*') {
            let cDepth = 1;
            i += 2;
            while (i < n && cDepth > 0) {
                if (src[i] === '/' && src[i + 1] === '*') {
                    cDepth++;
                    i += 2;
                } else if (src[i] === '*' && src[i + 1] === '/') {
                    cDepth--;
                    i += 2;
                } else {
                    i++;
                }
            }
            continue;
        }
        if (c === '{') depth++;
        else if (c === '}') {
            depth--;
            if (depth === 0) return i;
        }
        i++;
    }
    return -1;
}

function isConstantJsonExpr(expr) {
    let stripped = expr.replace(/"(?:\\.|[^"\\])*"/g, '');
    stripped = stripped.replace(/\b(true|false|null)\b/g, '');
    stripped = stripped.replace(/-?\d+(?:\.\d+)?/g, '');
    stripped = stripped.replace(/[\s{}[\]:,]/g, '');
    return stripped.length === 0;
}

function isConstantStubBody(body) {
    let inner = stripRustComments(body).trim();
    if (!inner) return false;
    if (inner.startsWith('Ok(') && inner.endsWith(')')) {
        inner = inner.slice(3, -1).trim();
    }
    if (inner.endsWith(';')) {
        inner = inner.slice(0, -1).trim();
    }

    let match = inner.match(/^Response::json\(\s*&json!\(([\s\S]*)\)\s*\)$/);
    if (match) {
        return isConstantJsonExpr(match[1]);
    }

    match = inner.match(/^Response::status_json\(\s*(\d+)\s*,\s*&json!\(([\s\S]*)\)\s*\)$/);
    if (match) {
        const status = Number(match[1]);
        const jsonBody = match[2];
        if (status === 503 && /"unavailable"/.test(jsonBody)) {
            return false;
        }
        return isConstantJsonExpr(jsonBody);
    }

    return false;
}

export function findRustStubs(source, fileLabel = '') {
    const stubs = [];
    const fnRegex = /\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(\s*(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*:\s*Request\s*\)\s*(?:->[^{]+)?\{/g;
    let m;
    while ((m = fnRegex.exec(source)) !== null) {
        const name = m[1];
        const argName = m[2];
        const openBraceIdx = m.index + m[0].length - 1;
        const closeBraceIdx = findMatchingBrace(source, openBraceIdx);
        if (closeBraceIdx === -1) continue;
        const body = source.slice(openBraceIdx + 1, closeBraceIdx);
        const bodyNoComments = stripRustComments(body);
        const argUnused =
            argName.startsWith('_') ||
            !new RegExp(`\\b${argName}\\b`).test(bodyNoComments);
        if (argUnused && isConstantStubBody(body)) {
            const line = source.slice(0, m.index).split('\n').length;
            stubs.push({ name, file: fileLabel, line });
        }
    }
    return stubs;
}

function walkFiles(dir, { skipDirs = new Set() } = {}) {
    if (!fs.existsSync(dir)) return [];
    const results = [];
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
        if (entry.name === '.DS_Store') continue;
        const full = path.join(dir, entry.name);
        if (entry.isDirectory()) {
            if (skipDirs.has(entry.name)) continue;
            results.push(...walkFiles(full, { skipDirs }));
        } else if (entry.isFile()) {
            results.push(full);
        }
    }
    return results;
}

function hashLocalFiles(absPaths) {
    if (absPaths.length === 0) return new Map();
    const out = gitExec(REPO_ROOT, ['hash-object', '--stdin-paths'], {
        input: `${absPaths.join('\n')}\n`,
    });
    const hashes = out.trimEnd().split('\n');
    const map = new Map();
    absPaths.forEach((p, idx) => {
        map.set(p, hashes[idx]);
    });
    return map;
}

function getUpstreamTreeBlobs(repoDir, ref, subdirs, prefixToStrip) {
    const map = new Map();
    let raw;
    try {
        raw = gitExec(repoDir, ['ls-tree', '-r', '-z', ref, '--', ...subdirs]);
    } catch {
        return map;
    }
    if (!raw) return map;
    for (const entry of raw.split('\0')) {
        if (!entry) continue;
        const tabIdx = entry.indexOf('\t');
        if (tabIdx === -1) continue;
        const meta = entry.slice(0, tabIdx).split(' ');
        const sha = meta[2];
        const filePath = entry.slice(tabIdx + 1);
        const rel = prefixToStrip && filePath.startsWith(prefixToStrip)
            ? filePath.slice(prefixToStrip.length)
            : filePath;
        if (rel === 'frontend/dist' || rel.startsWith('frontend/dist/')) continue;
        map.set(rel, { sha, gitPath: filePath });
    }
    return map;
}

function getLocalFrontendBlobs(pkg) {
    const localRoot = path.resolve(REPO_ROOT, pkg.local);
    const dirs = pkg.frontendDirs || ['frontend'];
    const absFiles = [];
    const relByAbs = new Map();
    for (const dir of dirs) {
        const absDir = path.join(localRoot, dir);
        const files = walkFiles(absDir, { skipDirs: new Set(['dist', 'node_modules', '.git']) });
        for (const f of files) {
            const rel = path.relative(localRoot, f).split(path.sep).join('/');
            if (rel.startsWith('frontend/dist/')) continue;
            absFiles.push(f);
            relByAbs.set(f, rel);
        }
    }
    const hashes = hashLocalFiles(absFiles);
    const out = new Map();
    for (const [abs, rel] of relByAbs.entries()) {
        out.set(rel, hashes.get(abs));
    }
    return out;
}

function deepEqual(a, b) {
    if (a === b) return true;
    if (a === null || b === null || typeof a !== typeof b) return false;
    if (Array.isArray(a) || Array.isArray(b)) {
        if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
        return a.every((v, i) => deepEqual(v, b[i]));
    }
    if (typeof a === 'object') {
        const ka = Object.keys(a).sort();
        const kb = Object.keys(b).sort();
        if (!deepEqual(ka, kb)) return false;
        return ka.every((k) => deepEqual(a[k], b[k]));
    }
    return false;
}

function isAllowlisted(allowlist, pkg, relFile) {
    const pkgLower = pkg.name.toLowerCase();
    const localLower = pkg.local.toLowerCase();
    const normFile = relFile.replace(/^\.\//, '');
    return (
        allowlist.find(
            (e) =>
                (String(e.package || '').toLowerCase() === pkgLower ||
                    String(e.package || '').toLowerCase() === localLower) &&
                String(e.file || '').replace(/^\.\//, '') === normFile,
        ) || null
    );
}

function normalizeFilterFiles(filesArg, pkg) {
    if (!filesArg) return null;
    const prefix = pkg.local !== '.' ? `${pkg.local.replace(/\/$/, '')}/` : '';
    return new Set(
        filesArg
            .split(',')
            .map((s) => s.trim().replace(/^\.\//, ''))
            .filter(Boolean)
            .map((s) => (prefix && s.startsWith(prefix) ? s.slice(prefix.length) : s)),
    );
}

export function checkPackage(pkg, { allowlist = [], filesFilter = null } = {}) {
    const repoDir = path.resolve(REPO_ROOT, pkg.upstream.repo);
    const localRoot = path.resolve(REPO_ROOT, pkg.local);
    const filterSet = normalizeFilterFiles(filesFilter, pkg);

    // 1. Frontend check
    const upstreamSubdirs = (pkg.upstreamFrontendDirs || ['frontend']).map((d) => `${pkg.upstream.prefix}${d}`);
    const stripPrefix = pkg.kind === 'kernel' ? '' : pkg.upstream.prefix;
    const upBlobs = getUpstreamTreeBlobs(repoDir, pkg.upstream.ref, upstreamSubdirs, stripPrefix);
    const localBlobs = getLocalFrontendBlobs(pkg);

    const allFiles = Array.from(new Set([...upBlobs.keys(), ...localBlobs.keys()])).sort();
    const frontend = {
        equal: 0,
        differs: [],
        upstreamOnly: [],
        localOnly: [],
        allowed: [],
    };

    for (const rel of allFiles) {
        if (filterSet && !filterSet.has(rel)) continue;
        const up = upBlobs.get(rel);
        const loc = localBlobs.get(rel);
        const allow = isAllowlisted(allowlist, pkg, rel);

        if (up && loc) {
            if (up.sha === loc) {
                frontend.equal++;
            } else if (allow) {
                frontend.allowed.push({ file: rel, status: 'differs', reason: allow.reason, task: allow.task });
            } else {
                frontend.differs.push(rel);
            }
        } else if (up && !loc) {
            if (allow) {
                frontend.allowed.push({ file: rel, status: 'upstream-only', reason: allow.reason, task: allow.task });
            } else {
                frontend.upstreamOnly.push(rel);
            }
        } else if (!up && loc) {
            if (allow) {
                frontend.allowed.push({ file: rel, status: 'local-only', reason: allow.reason, task: allow.task });
            } else {
                frontend.localOnly.push(rel);
            }
        }
    }

    // 2. Manifest check
    let manifest = { checked: false, differs: [], allowed: false };
    const wantManifest = pkg.manifest !== false && (!filterSet || filterSet.has('manifest.json'));
    if (wantManifest) {
        const upRaw = gitShowOptional(repoDir, `${pkg.upstream.ref}:${pkg.upstream.prefix}manifest.json`);
        const locPath = path.join(localRoot, 'manifest.json');
        const locRaw = fs.existsSync(locPath) ? fs.readFileSync(locPath, 'utf8') : null;
        if (upRaw || locRaw) {
            manifest.checked = true;
            const upJson = upRaw ? JSON.parse(upRaw) : {};
            const locJson = locRaw ? JSON.parse(locRaw) : {};
            const diffs = [];
            for (const key of MANIFEST_KEYS) {
                if (!deepEqual(upJson[key], locJson[key])) {
                    diffs.push({
                        key,
                        upstream: upJson[key] ?? null,
                        local: locJson[key] ?? null,
                    });
                }
            }
            const allow = isAllowlisted(allowlist, pkg, 'manifest.json');
            if (allow) {
                manifest.allowed = true;
            }
            manifest.differs = diffs;
        }
    }

    // 3. Route & Stub check (skipped when scoped to --files)
    let routes = { checked: false, upstreamCount: 0, localCount: 0, missing: [], rustOnly: [] };
    let stubs = [];
    if (!filterSet) {
        const upRoutesSrc = gitShowOptional(repoDir, `${pkg.upstream.ref}:${pkg.upstream.prefix}routes.php`);
        const hasRustRoutes = Boolean(pkg.rustRoutes?.length || pkg.coreRoutes);
        if (upRoutesSrc || hasRustRoutes) {
            routes.checked = true;
            const upRoutes = upRoutesSrc ? parsePhpRoutes(upRoutesSrc, pkg.routePrefix || '') : [];
            let locRoutes = [];
            if (pkg.coreRoutes) {
                const routerPath = path.join(REPO_ROOT, 'crates/dlabs-http/src/router.rs');
                if (fs.existsSync(routerPath)) {
                    locRoutes = parseRustRoutes(fs.readFileSync(routerPath, 'utf8'), {
                        corePrefix: pkg.routePrefix,
                    });
                }
            } else if (pkg.rustRoutes?.length) {
                for (const relRs of pkg.rustRoutes) {
                    const absRs = path.join(localRoot, relRs);
                    if (fs.existsSync(absRs)) {
                        locRoutes.push(...parseRustRoutes(fs.readFileSync(absRs, 'utf8')));
                    }
                }
            }

            const upMap = new Map(upRoutes.map((r) => [`${r.method} ${r.path}`, r]));
            const locMap = new Map(locRoutes.map((r) => [`${r.method} ${r.path}`, r]));
            routes.upstreamCount = upMap.size;
            routes.localCount = locMap.size;
            for (const [k, v] of upMap.entries()) {
                if (!locMap.has(k)) routes.missing.push(`${v.method} ${v.path}`);
            }
            for (const [k, v] of locMap.entries()) {
                if (!upMap.has(k)) routes.rustOnly.push(`${v.method} ${v.path}`);
            }
            routes.missing.sort();
            routes.rustOnly.sort();
        }

        const srcDir = path.join(localRoot, 'src');
        if (pkg.kind !== 'kernel' && fs.existsSync(srcDir)) {
            const rsFiles = walkFiles(srcDir).filter((f) => f.endsWith('.rs'));
            for (const f of rsFiles) {
                const rel = path.relative(localRoot, f).split(path.sep).join('/');
                stubs.push(...findRustStubs(fs.readFileSync(f, 'utf8'), rel));
            }
        }
    }

    const hasFailures =
        frontend.differs.length > 0 ||
        frontend.upstreamOnly.length > 0 ||
        frontend.localOnly.length > 0 ||
        routes.missing.length > 0 ||
        stubs.length > 0;

    return {
        name: pkg.name,
        kind: pkg.kind,
        local: pkg.local,
        frontend,
        manifest,
        routes,
        stubs,
        hasFailures,
    };
}

function selectPackages(allPackages, pkgArg) {
    if (!pkgArg) return allPackages;
    const q = pkgArg.toLowerCase();
    if (q === 'widgets') {
        return allPackages.filter((p) => p.kind === 'widget');
    }
    const found = allPackages.filter(
        (p) => p.name.toLowerCase() === q || p.local.toLowerCase() === q,
    );
    if (found.length === 0) {
        throw new Error(`Unknown package: ${pkgArg}`);
    }
    return found;
}

function runDiff(pkg, relFile) {
    const repoDir = path.resolve(REPO_ROOT, pkg.upstream.repo);
    const localRoot = path.resolve(REPO_ROOT, pkg.local);
    const normRel = relFile.replace(/^\.\//, '');
    const upstreamPath = `${pkg.upstream.prefix}${normRel}`;
    const upContent = gitShowOptional(repoDir, `${pkg.upstream.ref}:${upstreamPath}`);
    const localPath = path.join(localRoot, normRel);
    const localExists = fs.existsSync(localPath);

    if (upContent === null && !localExists) {
        console.error(`File not found in upstream or local: ${normRel}`);
        return 1;
    }
    if (upContent === null) {
        console.log(`local-only: ${localPath}`);
        return 0;
    }
    if (!localExists) {
        console.log(`upstream-only: ${pkg.upstream.ref}:${upstreamPath}`);
        return 0;
    }

    const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'parity-diff-'));
    const tmpFile = path.join(tmpDir, path.basename(normRel));
    try {
        fs.writeFileSync(tmpFile, upContent, 'utf8');
        try {
            execFileSync('git', ['diff', '--no-index', '--', tmpFile, localPath], {
                stdio: 'inherit',
            });
        } catch (err) {
            if (err.status !== 1) throw err;
        }
    } finally {
        fs.rmSync(tmpDir, { recursive: true, force: true });
    }
    return 0;
}

function formatMarkdown(results) {
    const lines = [];
    for (const r of results) {
        lines.push(`## ${r.name} (\`${r.local}\`)`);
        lines.push(
            `- Frontend: ${r.frontend.equal} equal, ${r.frontend.differs.length} differs, ${r.frontend.upstreamOnly.length} upstream-only, ${r.frontend.localOnly.length} local-only, ${r.frontend.allowed.length} allowed`,
        );
        if (r.frontend.differs.length) {
            lines.push(`  - differs: ${r.frontend.differs.join(', ')}`);
        }
        if (r.frontend.upstreamOnly.length) {
            lines.push(`  - upstream-only: ${r.frontend.upstreamOnly.join(', ')}`);
        }
        if (r.frontend.localOnly.length) {
            lines.push(`  - local-only: ${r.frontend.localOnly.join(', ')}`);
        }
        if (r.frontend.allowed.length) {
            lines.push(
                `  - allowed: ${r.frontend.allowed.map((a) => `${a.file} [${a.status}: ${a.task}]`).join(', ')}`,
            );
        }
        if (r.manifest.checked) {
            const keys = r.manifest.differs.map((d) => d.key);
            const tag = r.manifest.allowed ? ' (allowed)' : '';
            lines.push(`- Manifest differing keys${tag}: ${keys.length ? keys.join(', ') : 'none'}`);
        }
        if (r.routes.checked) {
            lines.push(
                `- Routes: ${r.routes.localCount}/${r.routes.upstreamCount} local/upstream, ${r.routes.missing.length} missing, ${r.routes.rustOnly.length} rust-only`,
            );
            if (r.routes.missing.length) {
                lines.push(`  - missing: ${r.routes.missing.join(', ')}`);
            }
            if (r.routes.rustOnly.length) {
                lines.push(`  - rust-only: ${r.routes.rustOnly.join(', ')}`);
            }
        }
        lines.push(`- Stubs: ${r.stubs.length}`);
        if (r.stubs.length) {
            lines.push(`  - ${r.stubs.map((s) => `${s.name} (${s.file}:${s.line})`).join(', ')}`);
        }
        lines.push('');
    }
    return lines.join('\n');
}

function parseCliArgs(argv) {
    const args = { package: null, all: false, files: null, diff: null, json: false };
    for (let i = 0; i < argv.length; i++) {
        const a = argv[i];
        if (a === '--package' && argv[i + 1]) args.package = argv[++i];
        else if (a === '--all') args.all = true;
        else if (a === '--files' && argv[i + 1]) args.files = argv[++i];
        else if (a === '--diff' && argv[i + 1]) args.diff = argv[++i];
        else if (a === '--json') args.json = true;
    }
    return args;
}

export function main(argv = process.argv.slice(2)) {
    const cli = parseCliArgs(argv);
    const config = JSON.parse(fs.readFileSync(DEFAULT_PACKAGES_PATH, 'utf8'));
    const allowlist = fs.existsSync(DEFAULT_ALLOWLIST_PATH)
        ? JSON.parse(fs.readFileSync(DEFAULT_ALLOWLIST_PATH, 'utf8'))
        : [];

    const selected = selectPackages(config.packages, cli.all ? null : cli.package);

    if (cli.diff) {
        if (selected.length !== 1) {
            console.error('--diff requires --package <name>');
            process.exit(2);
        }
        process.exit(runDiff(selected[0], cli.diff));
    }

    const results = selected.map((pkg) =>
        checkPackage(pkg, { allowlist, filesFilter: cli.files }),
    );

    if (cli.json) {
        console.log(JSON.stringify({ generatedAt: new Date().toISOString(), packages: results }, null, 2));
    } else {
        console.log(formatMarkdown(results));
    }

    const anyFail = results.some((r) => r.hasFailures);
    process.exit(anyFail ? 1 : 0);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
    main();
}
