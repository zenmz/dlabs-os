<?php

namespace App\Plugins\DCalendar\Http\Controllers;

use App\Http\Controllers\Controller;
use App\Plugins\DCalendar\Support\Preferences;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class PreferenceController extends Controller
{
    public function __construct(private Preferences $preferences) {}

    public function show(): JsonResponse
    {
        return response()->json(['preferences' => $this->preferences->get()]);
    }

    public function update(Request $request): JsonResponse
    {
        return response()->json(['preferences' => $this->preferences->update($request->all())]);
    }
}
