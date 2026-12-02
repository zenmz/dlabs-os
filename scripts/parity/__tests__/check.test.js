import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

import {
    parsePhpRoutes,
    parseRustRoutes,
    findRustStubs,
    checkPackage,
} from '../check.mjs';

test('parsePhpRoutes handles nested prefix groups, optional params, and match([...])', () => {
    const php = `<?php
Route::prefix('api/plugins/dcode')->name('api.plugins.dcode.')->middleware(['browser.origin'])->group(function () {
    Route::get('/git/repos', [GitController::class, 'repos']);
    Route::prefix('projects/{project}/docs')->group(function () {
        Route::get('/{entity?}', [DocController::class, 'show']);
        Route::match(['get', 'POST'], '/{entity}/preview', [DocController::class, 'preview']);
    });
    Route::post('/after-nested', [AfterController::class, 'run']);
});
`;
    const routes = parsePhpRoutes(php, '/api/plugins/dcode');
    assert.deepEqual(
        routes.map((r) => `${r.method} ${r.path}`),
        [
            'GET /git/repos',
            'GET /projects/:x/docs/:x',
            'GET /projects/:x/docs/:x/preview',
            'POST /projects/:x/docs/:x/preview',
            'POST /after-nested',
        ],
    );
});

test('parseRustRoutes handles concat! prefixes, add_route!, router methods, and skips macro_rules!', () => {
    const rs = `
macro_rules! add_route {
    ($r:ident, get, $path:expr, $handler:expr) => {
        $r.get($path, $handler);
        $r.get(concat!("/api/plugins/dproject", $path), $handler);
    };
}

pub fn build_router() -> Router {
    let mut r = Router::new();
    let _x = params.get("filter");
    add_route!(r, post, "/projects/:id/sharing/invite", invite_sharing);
    r.get(concat!("/git", "/repos"), git::repos);
    r.put("/tasks/:task/dependencies", tasks::deps);
    r
}
`;
    const routes = parseRustRoutes(rs);
    assert.deepEqual(
        routes.map((r) => `${r.method} ${r.path}`),
        [
            'POST /projects/:x/sharing/invite',
            'GET /git/repos',
            'PUT /tasks/:x/dependencies',
        ],
    );
});

test('parseRustRoutes extracts Axum .route() chains filtered by corePrefix', () => {
    const rs = `
Router::new()
    .route("/api/plugins/dsystem/items", get(items))
    .route("/api/plugins/dsystem/updates/{name}", get(repo))
    .route(concat!("/api/plugins/dsystem", "/updates"), get(list).put(save))
    .route("/api/other/ignored", get(other))
`;
    const routes = parseRustRoutes(rs, { corePrefix: '/api/plugins/dsystem' });
    assert.deepEqual(
        routes.map((r) => `${r.method} ${r.path}`),
        [
            'GET /items',
            'GET /updates/:x',
            'GET /updates',
            'PUT /updates',
        ],
    );
});

test('findRustStubs detects constant json responses and excludes honest 503 unavailable', () => {
    const rs = `
pub fn git_unstage(_req: Request) -> Response {
    Response::json(&json!({ "ok": true }))
}

pub fn run_audit(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::status_json(202, &json!({ "status": "queued" })))
}

pub fn agent_audits_asks_store(_req: Request) -> Response {
    Response::status_json(503, &json!({ "status": "unavailable", "message": "Audit runner is not enabled." }))
}

pub fn handle_store_key_status(_req: Request) -> Result<Response, ApiError> {
    Ok(Response::json(&json!({ "exists": keyvault::exists("store") })))
}
`;
    const stubs = findRustStubs(rs, 'src/routes.rs');
    assert.deepEqual(
        stubs.map((s) => s.name),
        ['git_unstage', 'run_audit'],
    );
});

test('allowlisted frontend differences are not counted as failures', () => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'parity-allowlist-'));
    try {
        const upRepo = path.join(tmp, 'upstream');
        fs.mkdirSync(path.join(upRepo, 'frontend'), { recursive: true });
        execFileSync('git', ['init', '-b', 'main'], { cwd: upRepo });
        execFileSync('git', ['config', 'user.email', 'test@example.com'], { cwd: upRepo });
        execFileSync('git', ['config', 'user.name', 'Test'], { cwd: upRepo });
        fs.writeFileSync(path.join(upRepo, 'frontend/api.js'), 'export const host = "laravel";\n');
        fs.writeFileSync(path.join(upRepo, 'frontend/App.svelte'), '<h1>Same</h1>\n');
        execFileSync('git', ['add', '.'], { cwd: upRepo });
        execFileSync('git', ['commit', '-m', 'init'], { cwd: upRepo });

        const localPkg = path.join(tmp, 'local');
        fs.mkdirSync(path.join(localPkg, 'frontend'), { recursive: true });
        fs.writeFileSync(path.join(localPkg, 'frontend/api.js'), 'export const host = "rust";\n');
        fs.writeFileSync(path.join(localPkg, 'frontend/App.svelte'), '<h1>Same</h1>\n');

        const pkg = {
            name: 'Demo',
            kind: 'plugin',
            local: localPkg,
            upstream: { repo: upRepo, ref: 'main', prefix: '' },
            manifest: false,
        };

        const withoutAllow = checkPackage(pkg, { allowlist: [] });
        assert.equal(withoutAllow.hasFailures, true);
        assert.deepEqual(withoutAllow.frontend.differs, ['frontend/api.js']);

        const withAllow = checkPackage(pkg, {
            allowlist: [
                {
                    package: 'Demo',
                    file: 'frontend/api.js',
                    reason: 'Rust host base URL',
                    task: 'DM1',
                },
            ],
        });
        assert.equal(withAllow.hasFailures, false);
        assert.deepEqual(withAllow.frontend.differs, []);
        assert.equal(withAllow.frontend.allowed.length, 1);
    } finally {
        fs.rmSync(tmp, { recursive: true, force: true });
    }
});
