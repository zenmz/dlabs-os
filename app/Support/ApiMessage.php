<?php

namespace App\Support;

use Illuminate\Http\JsonResponse;

// Backend→UI error contract {message, key, params}; `message` stays filled via __() for non-UI consumers, the frontend re-translates from key+params (kernel/lib/apiError.js).
class ApiMessage
{
    public static function error(string $key, array $params = [], int $status = 422): JsonResponse
    {
        return response()->json(self::payload($key, $params), $status);
    }

    public static function payload(string $key, array $params = []): array
    {
        return [
            'message' => __($key, $params),
            'key' => $key,
            'params' => $params,
        ];
    }
}
