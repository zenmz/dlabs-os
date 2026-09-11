<?php

use App\Mcp\Servers\DlabsServer;
use Laravel\Mcp\Facades\Mcp;

// Satu MCP server yang diakses asisten AI (aichatd → claude CLI) via HTTP di port Octane
// (mis. http://127.0.0.1:5758/mcp/dlabs). Tool-nya diagregasi dari plugin/widget lewat
// McpToolRegistry. Diproteksi bearer token bersama (VerifyMcpToken / AICHAT_MCP_TOKEN) —
// single-user localhost, bukan multi-tenant.
Mcp::web('/mcp/dlabs', DlabsServer::class)->middleware('mcp.token');
