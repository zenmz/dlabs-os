<?php

namespace App\Plugins\DCalendar\Support;

use Carbon\CarbonImmutable;
use DateTimeImmutable;
use DateTimeZone;
use InvalidArgumentException;
use RRule\RRule;
use Throwable;

/** Converts the dialog's structured recurrence to the stored RRULE subset and back. */
class Recurrence
{
    public const FREQS = ['daily', 'weekly', 'monthly', 'yearly'];

    public const BYDAY_PATTERN = '/^(-1|[1-4])?(MO|TU|WE|TH|FR|SA|SU)$/';

    public const WEEKDAYS = ['SU', 'MO', 'TU', 'WE', 'TH', 'FR', 'SA'];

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

        $rule = implode(';', $parts);
        self::assertValid($rule);

        return $rule;
    }

    /** The RRULE library is the judge of combinations the field rules cannot see (e.g. numbered BYDAY with WEEKLY). */
    public static function assertValid(string $rrule): void
    {
        try {
            new RRule([...self::parse($rrule), 'DTSTART' => new DateTimeImmutable('2026-01-01 00:00:00', new DateTimeZone('UTC'))]);
        } catch (Throwable $e) {
            throw new InvalidArgumentException('rrule: '.$e->getMessage(), 0, $e);
        }
    }

    // A day shift is only well defined for plain weekdays; numbered weekdays and month days cross month boundaries ambiguously.
    public static function canShiftDays(string $rrule): bool
    {
        $map = self::parse($rrule);
        if (isset($map['BYMONTHDAY'])) {
            return false;
        }
        foreach (isset($map['BYDAY']) ? explode(',', $map['BYDAY']) : [] as $code) {
            if (! preg_match('/^(MO|TU|WE|TH|FR|SA|SU)$/', $code)) {
                return false;
            }
        }

        return true;
    }

    /** Rotates plain BYDAY weekdays by a day delta, so dragging a whole weekly series to another day keeps its pattern. */
    public static function shiftDays(string $rrule, int $days): string
    {
        if (! self::canShiftDays($rrule)) {
            throw new InvalidArgumentException('rrule: day shift');
        }
        $map = self::parse($rrule);
        if ($days === 0 || ! isset($map['BYDAY'])) {
            return $rrule;
        }
        $map['BYDAY'] = implode(',', array_map(
            fn ($code) => self::WEEKDAYS[((array_search($code, self::WEEKDAYS, true) + $days) % 7 + 7) % 7],
            explode(',', $map['BYDAY']),
        ));

        return self::build($map);
    }

    public static function withCount(string $rrule, int $count): string
    {
        $map = self::parse($rrule);
        unset($map['UNTIL']);
        $map['COUNT'] = (string) $count;

        return self::build($map);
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

    // Ends at the close of the local day before the split: the dialog shows UNTIL as a local date, so an instant inside the split day would read back as that day and re-include it.
    public static function truncate(string $rrule, CarbonImmutable $splitStart, bool $allDay, string $tzid): string
    {
        $map = self::parse($rrule);
        unset($map['COUNT'], $map['UNTIL']);
        $map['UNTIL'] = $allDay
            ? $splitStart->subDay()->format('Ymd')
            : $splitStart->setTimezone($tzid)->subDay()->endOfDay()->utc()->format('Ymd\THis\Z');

        return self::build($map);
    }

    private static function build(array $map): string
    {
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
