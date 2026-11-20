<?php

namespace App\Licensing\Verifier;

use App\Licensing\Governance\AuthorityEvent;
use App\Licensing\License\IssuerEvent;

/** Pure fork detection: reports equivocation evidence, never picks a canonical branch. Fork = same issuer_pubkey + sequence with different event_hash, or two children of one prev_event_hash. */
final class ForkDetector
{
    /**
     * @param  IssuerEvent[]  $events  all events from ONE issuer_pubkey
     * @return array<int, array{type: string, key: int|string, event_hashes: string[]}>
     */
    public static function detectIssuerForks(array $events): array
    {
        return self::detect(
            $events,
            fn (IssuerEvent $e) => $e->sequence,
            fn (IssuerEvent $e) => $e->eventHash(),
            fn (IssuerEvent $e) => $e->prevEventHash,
        );
    }

    /**
     * @param  AuthorityEvent[]  $events  all events from ONE authority_id
     * @return array<int, array{type: string, key: int|string, event_hashes: string[]}>
     */
    public static function detectAuthorityForks(array $events): array
    {
        return self::detect(
            $events,
            fn (AuthorityEvent $e) => $e->authoritySequence,
            fn (AuthorityEvent $e) => $e->eventHash(),
            fn (AuthorityEvent $e) => $e->prevAuthorityHash,
        );
    }

    public static function hasFork(array $forks): bool
    {
        return $forks !== [];
    }

    /**
     * @template T
     *
     * @param  T[]  $events
     * @param  callable(T): int  $sequenceOf
     * @param  callable(T): string  $hashOf
     * @param  callable(T): ?string  $prevOf
     * @return array<int, array{type: string, key: int|string, event_hashes: string[]}>
     */
    private static function detect(array $events, callable $sequenceOf, callable $hashOf, callable $prevOf): array
    {
        $forks = [];

        $bySequence = [];
        foreach ($events as $event) {
            $bySequence[$sequenceOf($event)][] = $hashOf($event);
        }
        foreach ($bySequence as $sequence => $hashes) {
            $unique = array_values(array_unique($hashes));
            if (count($unique) > 1) {
                $forks[] = ['type' => 'same_sequence', 'key' => $sequence, 'event_hashes' => $unique];
            }
        }

        $byPrev = [];
        foreach ($events as $event) {
            $prev = $prevOf($event);
            if ($prev === null) {
                continue;
            }
            $byPrev[$prev][] = $hashOf($event);
        }
        foreach ($byPrev as $prev => $hashes) {
            $unique = array_values(array_unique($hashes));
            if (count($unique) > 1) {
                $forks[] = ['type' => 'same_prev', 'key' => $prev, 'event_hashes' => $unique];
            }
        }

        return $forks;
    }
}
