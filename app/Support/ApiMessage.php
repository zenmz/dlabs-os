<?php

namespace App\Support;

use Illuminate\Http\JsonResponse;

// Kontrak error backend→UI: {message, key, params}. `message` tetap diisi (lewat
// __()) supaya konsumen non-UI (curl, MCP, log) tetap terbaca; frontend memakai
// `key`+`params` lewat kernel/lib/apiError.js untuk menerjemahkan ulang di sisi klien
// kalau locale aktifnya beda dari locale server saat request diproses.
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
