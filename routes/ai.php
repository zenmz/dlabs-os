<?php

use App\Mcp\Servers\DlabsServer;
use Laravel\Mcp\Facades\Mcp;

// MCP server for the AI assistant over HTTP on the Octane port; tools are aggregated by McpToolRegistry and guarded by VerifyMcpToken.
Mcp::web('/mcp/dlabs', DlabsServer::class)->middleware('mcp.token');
