<?php

namespace App\Plugins\DCalendar\Support;

use Carbon\CarbonImmutable;
use InvalidArgumentException;

/** Converts the dialog's structured recurrence to the stored RRULE subset and back. */
class Recurrence
{
    public const FREQS = ['daily', 'weekly', 'monthly', 'yearly'];

    public const BYDAY_PATTERN = '/^(-1|[1-4])?(MO|TU|WE|TH|FR|SA|SU)$/';

    /** @param array{freq:string, interval?:int, byday?:string[], bymonthday?:int, count?:int, until?:string} $r */
    public static function toRrule(array $r, bool $allDay, string $tzid): string
    {
        $freq = strtolower($r['freq'] ?? '');
        if (! in_array($freq, self::FREQS, true)) {
            throw new InvalidArgumentException('freq');
        }

        $parts = ['FREQ='.strtoupper($freq)];
        $interval = (int) ($r['interval'] ?? 1);
        if ($interval > 1) {
            $parts[] = 'INTERVAL='.$interval;
        }
        $byday = array_values(array_unique(array_map('strtoupper', $r['byday'] ?? [])));
        foreach ($byday as $day) {
            if (! preg_match(self::BYDAY_PATTERN, $day)) {
                throw new InvalidArgumentException('byday');
            }
        }
        if ($byday !== []) {
            $parts[] = 'BYDAY='.implode(',', $byday);
        }
        if (! empty($r['bymonthday'])) {
            $parts[] = 'BYMONTHDAY='.(int) $r['bymonthday'];
        }
        if (! empty($r['count'])) {
            $parts[] = 'COUNT='.(int) $r['count'];
        } elseif (! empty($r['until'])) {
            $parts[] = 'UNTIL='.self::untilValue($r['until'], $allDay, $tzid);
        }

        return implode(';', $parts);
    }

    public static function fromRrule(?string $rrule, bool $allDay, string $tzid): ?array
    {
        if ($rrule === null || $rrule === '') {
            return null;
        }
        $map = self::parse($rrule);
        $out = [
            'freq' => strtolower($map['FREQ']),
            'interval' => (int) ($map['INTERVAL'] ?? 1),
            'byday' => isset($map['BYDAY']) ? explode(',', $map['BYDAY']) : [],
            'bymonthday' => isset($map['BYMONTHDAY']) ? (int) $map['BYMONTHDAY'] : null,
            'count' => isset($map['COUNT']) ? (int) $map['COUNT'] : null,
            'until' => null,
        ];
        if (isset($map['UNTIL'])) {
            $out['until'] = $allDay
                ? CarbonImmutable::createFromFormat('Ymd', substr($map['UNTIL'], 0, 8), 'UTC')->toDateString()
                : CarbonImmutable::createFromFormat('Ymd\THis\Z', $map['UNTIL'], 'UTC')->setTimezone($tzid)->toDateString();
        }

        return $out;
    }

    /** Ends the rule just before `$before` (UTC instant, or date for all-day); COUNT is dropped because UNTIL now bounds it. */
    public static function truncate(string $rrule, CarbonImmutable $before, bool $allDay): string
    {
        $map = self::parse($rrule);
        unset($map['COUNT'], $map['UNTIL']);
        $map['UNTIL'] = $allDay
            ? $before->subDay()->format('Ymd')
            : $before->utc()->subSecond()->format('Ymd\THis\Z');

        return implode(';', array_map(fn ($k, $v) => "$k=$v", array_keys($map), $map));
    }

    /** @return array<string,string> */
    public static function parse(string $rrule): array
    {
        $map = [];
        foreach (explode(';', preg_replace('/^RRULE:/i', '', trim($rrule))) as $pair) {
            if ($pair === '' || ! str_contains($pair, '=')) {
                continue;
            }
            [$k, $v] = explode('=', $pair, 2);
            $map[strtoupper($k)] = $v;
        }
        if (! isset($map['FREQ'])) {
            throw new InvalidArgumentException('freq');
        }

        return $map;
    }

    // An inclusive local end date becomes the last instant of that day, so the occurrence on it is kept.
    private static function untilValue(string $date, bool $allDay, string $tzid): string
    {
        $day = CarbonImmutable::createFromFormat('Y-m-d', $date, $allDay ? 'UTC' : $tzid);

        return $allDay ? $day->format('Ymd') : $day->endOfDay()->utc()->format('Ymd\THis\Z');
    }
}
