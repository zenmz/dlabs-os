<?php

use App\AgentMesh\Answering\AgentScopeServer;
use App\AgentMesh\Answering\VerifyAgentScope;
use Laravel\Mcp\Facades\Mcp;

Mcp::web('/mcp/agent', AgentScopeServer::class)->middleware(VerifyAgentScope::class);
