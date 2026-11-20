<?php

namespace App\AgentMesh\Schedule;

use Closure;
use InvalidArgumentException;
use Throwable;

/**
 * Read-only registry of dated items packages publish for the owner's calendar view; neither side depends on the
 * other. Items never feed availability or `currentBlock()`. Each source is read on its own, so a slow one never
 * holds back the others.
 */
class ScheduleSources
{
    public const ITEMS_MAX = 500;

    public const OPEN_INTENT_MAX_BYTES = 2048;

    /** @var array<string, array{label: string, items: Closure(string, string): iterable}> */
    private array $sources = [];

    /** @param  Closure(string $from, string $to): iterable<array>  $itemsBetween  ISO-8601 bounds */
    public function register(string $id, string $label, Closure $itemsBetween): void
    {
        if (! preg_match('/^[a-z0-9][a-z0-9_-]*\.[a-z0-9_]+$/', $id)) {
            throw new InvalidArgumentException("Schedule source id must be {package}.{name}: {$id}");
        }
        $this->sources[$id] = ['label' => $label, 'items' => $itemsBetween];
    }

    /** @return list<array{id: string, label: string}> */
    public function list(): array
    {
        ksort($this->sources);

        return array_map(fn ($id) => ['id' => $id, 'label' => $this->sources[$id]['label']], array_keys($this->sources));
    }

    /** @return array{status: 'ok'|'unavailable', items: list<array>} */
    public function itemsFrom(string $id, string $from, string $to): array
    {
        $source = $this->sources[$id] ?? null;
        if ($source === null) {
            return ['status' => 'unavailable', 'items' => []];
        }
        try {
            $items = [];
            foreach (($source['items'])($from, $to) as $item) {
                if (($clean = $this->clean($item)) !== null) {
                    $items[] = $clean;
                }
                if (count($items) >= self::ITEMS_MAX) {
                    break;
                }
            }
        } catch (Throwable $e) {
            report($e);

            return ['status' => 'unavailable', 'items' => []];
        }

        return ['status' => 'ok', 'items' => $items];
    }

    /** An ISO-8601 date (`2026-11-30`) or date-time with offset. */
    private static function isTime(mixed $value): bool
    {
        return is_string($value)
            && preg_match('/^\d{4}-\d{2}-\d{2}(T\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2}))?$/', $value) === 1
            && strtotime($value) !== false;
    }

    /** `{ref, title, all_day, starts_at|due_date, ends_at?, status?, open_intent}`; anything else is dropped. */
    private function clean(mixed $item): ?array
    {
        if (! is_array($item) || ! is_string($item['ref'] ?? null) || ! is_string($item['title'] ?? null)
            || ! is_bool($item['all_day'] ?? null) || ! is_array($item['open_intent'] ?? null)) {
            return null;
        }
        $when = self::isTime($item['starts_at'] ?? null) ? ['starts_at' => $item['starts_at']]
            : (self::isTime($item['due_date'] ?? null) ? ['due_date' => $item['due_date']] : null);
        $intent = json_encode($item['open_intent']);
        if ($when === null || (($item['ends_at'] ?? null) !== null && ! self::isTime($item['ends_at']))
            || $intent === false || strlen($intent) > self::OPEN_INTENT_MAX_BYTES) {
            return null;
        }

        return array_filter([
            'ref' => mb_substr($item['ref'], 0, 128),
            'title' => mb_substr($item['title'], 0, 255),
            'all_day' => $item['all_day'],
            ...$when,
            'ends_at' => $item['ends_at'] ?? null,
            'status' => is_string($item['status'] ?? null) ? mb_substr($item['status'], 0, 32) : null,
            'open_intent' => $item['open_intent'],
        ], fn ($v) => $v !== null);
    }
}
