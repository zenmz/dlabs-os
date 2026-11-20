<?php

return [
    // Off until the deploy that registers AgentMeshServiceProvider and the roster publishers; legacy agent traffic is ungated while off.
    'enabled' => (bool) env('AGENT_MESH_ENABLED', false),

    // A long-running action (handler returned `pending`) that does not complete within this many minutes ends as `failed`.
    'async_max_minutes' => (int) env('AGENT_MESH_ASYNC_MAX_MINUTES', 240),
];
