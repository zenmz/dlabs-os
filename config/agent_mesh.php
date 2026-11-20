<?php

return [
    // Off until the deploy that registers AgentMeshServiceProvider and the roster publishers; legacy agent traffic is ungated while off.
    'enabled' => (bool) env('AGENT_MESH_ENABLED', false),
];
