<?php

namespace App\AgentMesh\Inbound;

use App\AgentMesh\Mesh\AgentMessages;

/** Reads handler output strictly: only real strings go to a peer, never an encoded structure or a cast. */
final class ResultFields
{
    public const NO_TEXT = 'The capability returned no text.';

    /** @param  array<string, mixed>|null  $result */
    public static function text(?array $result, string $key = 'text'): string
    {
        $value = $result[$key] ?? null;

        return is_string($value) && mb_check_encoding($value, 'UTF-8') ? mb_substr($value, 0, AgentMessages::TEXT_MAX) : self::NO_TEXT;
    }

    /** @return list<string> */
    public static function strings(?array $result, string $key, int $max = 20, int $chars = 500): array
    {
        $values = $result[$key] ?? [];
        if (! is_array($values)) {
            return [];
        }

        return array_slice(array_values(array_map(
            fn (string $v) => mb_substr($v, 0, $chars),
            array_filter($values, fn ($v) => is_string($v) && mb_check_encoding($v, 'UTF-8')),
        )), 0, $max);
    }

    public static function cost(?array $result): float
    {
        $cost = $result['cost'] ?? 0;

        return is_int($cost) || is_float($cost) ? max(0.0, (float) $cost) : 0.0;
    }

    public const DATA_MAX_BYTES = 64_000;

    /**
     * Structured `data` for an `agent.answer`: a JSON object of at most 64 KB, or null. Only model-free
     * capabilities may send it; the caller decides that.
     *
     * @return array<string, mixed>|null
     */
    public static function data(?array $result): ?array
    {
        $data = $result['data'] ?? null;
        if (! is_array($data) || ($data !== [] && array_is_list($data))) {
            return null;
        }
        $encoded = json_encode($data, JSON_PRESERVE_ZERO_FRACTION);

        return $encoded !== false && strlen($encoded) <= self::DATA_MAX_BYTES ? $data : null;
    }

    /** @return array<string, mixed> */
    public static function artifacts(?array $result): array
    {
        $artifacts = $result['artifacts'] ?? [];
        $encoded = is_array($artifacts) ? json_encode($artifacts) : false;

        return $encoded !== false && strlen($encoded) <= 200_000 ? $artifacts : [];
    }
}
