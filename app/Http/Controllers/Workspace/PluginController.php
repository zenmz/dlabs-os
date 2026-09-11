<?php

namespace App\Http\Controllers\Workspace;

use App\Http\Controllers\Controller;
use App\Support\PluginManager;
use Illuminate\Http\JsonResponse;

class PluginController extends Controller
{
    public function index(PluginManager $plugins): JsonResponse
    {
        return response()->json($plugins->all());
    }
}
