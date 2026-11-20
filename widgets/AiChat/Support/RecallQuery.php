<?php

namespace App\Widgets\AiChat\Support;

/** Database-free `recall` search logic, kept separate so it is directly testable (FTS5 deliberately not used; thresholds in docs/00-reference/50-workspace/50-mcp-tools.md). */
final class RecallQuery
{
    /** Shorter tokens are dropped: they match everywhere, so they carry no signal. */
    private const MIN_TOKEN_LENGTH = 2;

    /**
     * Quoted phrases are kept whole so exact matches stay requestable.
     *
     * @return string[] lowercase unique tokens, in first-seen order
     */
    public static function tokens(string $query): array
    {
        $query = mb_strtolower(trim($query));
        if ($query === '') {
            return [];
        }

        $tokens = [];
        // Quoted phrases first, then the rest split per word.
        if (preg_match_all('/"([^"]+)"/u', $query, $matches)) {
            foreach ($matches[1] as $phrase) {
                $phrase = trim($phrase);
                if ($phrase !== '') {
                    $tokens[] = $phrase;
                }
            }
            $query = preg_replace('/"[^"]+"/u', ' ', $query) ?? $query;
        }

        foreach (preg_split('/[^\p{L}\p{N}_-]+/u', $query, -1, PREG_SPLIT_NO_EMPTY) ?: [] as $word) {
            if (mb_strlen($word) >= self::MIN_TOKEN_LENGTH) {
                $tokens[] = $word;
            }
        }

        return array_values(array_unique($tokens));
    }

    /**
     * Token coverage dominates; repeats add only a sqrt bonus; recency is an additive tie-breaker
     * (max +2, never a multiplier, so a coverage step of 10 always outweighs age).
     *
     * @param  string[]  $tokens
     */
    public static function score(string $content, string $role, array $tokens, int $ageDays): float
    {
        if ($tokens === []) {
            return 0.0;
        }

        $haystack = mb_strtolower($content);
        $coverage = 0;
        $repeats = 0;
        foreach ($tokens as $token) {
            $hits = mb_substr_count($haystack, $token);
            if ($hits > 0) {
                $coverage++;
                $repeats += $hits;
            }
        }

        if ($coverage === 0) {
            return 0.0;
        }

        $score = $coverage * 10.0 + sqrt(max(0, $repeats - $coverage));

        if ($role === 'user') {
            $score += 0.5;
        }

        // Recency bonus: +2 today, linear decay to 0 at day 360.
        return $score + 2.0 * max(0.0, 1.0 - (max(0, $ageDays) / 360));
    }

    /**
     * Excerpt around the first match rather than the message start, so the hit stays visible.
     *
     * @param  string[]  $tokens
     */
    public static function snippet(string $content, array $tokens, int $radius = 120): string
    {
        $content = trim(preg_replace('/\s+/u', ' ', $content) ?? $content);
        $length = mb_strlen($content);
        $max = $radius * 2;

        if ($length <= $max) {
            return $content;
        }

        $position = null;
        $haystack = mb_strtolower($content);
        foreach ($tokens as $token) {
            $found = mb_strpos($haystack, $token);
            if ($found !== false && ($position === null || $found < $position)) {
                $position = $found;
            }
        }

        if ($position === null) {
            return mb_substr($content, 0, $max).'…';
        }

        $start = max(0, $position - $radius);
        $excerpt = mb_substr($content, $start, $max);

        return ($start > 0 ? '…' : '').$excerpt.($start + $max < $length ? '…' : '');
    }
}
