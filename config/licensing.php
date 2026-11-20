<?php

use App\Licensing\DomainSeparation;

return [
    'network_id' => DomainSeparation::NETWORK_ID,

    // Fallback root policy used only until a `licensing_root_policy` Setting row exists (RootPolicyStore); empty root_keys = no root configured, so root-authored ingest fails closed.
    'root_policy' => [
        // `?: default`, not env()'s default arg: a present-but-empty env yields '', and (int) '' = 0 breaks the policy (threshold 0 rejected, valid_until 0 already expired).
        'epoch' => (int) (env('LICENSING_ROOT_EPOCH') ?: 1),
        'threshold' => (int) (env('LICENSING_ROOT_THRESHOLD') ?: 2),
        'valid_from' => (int) (env('LICENSING_ROOT_VALID_FROM') ?: 0),
        'valid_until' => ($vu = env('LICENSING_ROOT_VALID_UNTIL')) !== null && $vu !== '' ? (int) $vu : null,
        // Genesis may be baked in via env (JSON array of {key_id,pubkey}, public keys only); lenient parse: broken JSON = [] = fail-closed; `license:root-policy:seed` is the strict path.
        'root_keys' => is_array($k = json_decode((string) env('LICENSING_ROOT_KEYS', '[]'), true)) ? $k : [],
    ],

    // Gate for POST /root/bootstrap (UI prototype, deliberately insecure: private key generated server-side). Default off; never enable in production .env.
    'allow_insecure_ui_bootstrap' => (bool) env('LICENSING_INSECURE_UI_BOOTSTRAP', false),

    // Trial length per product in days; kept here, not in the package manifest, so a package cannot grant itself a perpetual trial. `default` 0 = no trial (fail-closed); 30-day cap enforced by TrialService.
    'trial_days' => [
        'default' => 0,
        'dlabsos-dkit' => 30,
        // Core gets the full 30-day trial; without this row an armed `core_gate` on an install with no entitlement locks the owner out on the first request.
        'dlabsos-core' => 30,
    ],

    // CORE license gate (restricted shell). Default off: enabling it requires the `dlabsos-core` entitlement everywhere except the recovery surfaces in kernel/license/restrictedShell.js; enable only after the trial is proven on a real install.
    'core_gate' => (bool) env('LICENSING_CORE_GATE', false),

    // Surfaces that stay open without a core license: not a "free" list but what is needed to recover (buy/activate a license, mesh sync, bundle import, backup, diagnosing the gate). Kept server-side so `GateReadiness` can compute arming impact from the same list; the frontend reads it via `/api/licenses/status`. Of the widgets only `metrics` is listed; others are hidden by the gate (`surfacesBlockedByCoreGate`).
    'recovery_surfaces' => [
        'dmarket',
        'dmarket-catalog',
        'dmarket-governance',
        'dmarket-order-approval',
        'dmarket-release-publishing',
        'dmarket-reseller',
        'dmarket-reseller-admin',
        // Cert signing-request paths (operational-signer/reseller/release-signer): this node is also a seller, so recovery can depend on issuing certs.
        'dmarket-ops',
        'dsystem',
        // Recovery often comes from ANOTHER node via DChat, so the gate must not close that remote path.
        'dchat',

        // Widget: machine diagnosis while the desktop is locked.
        'metrics',
    ],
];
