<?php

namespace Tests\Unit\Licensing;

use App\Licensing\License\IssuerEvent;
use App\Licensing\Verifier\ForkDetector;
use PHPUnit\Framework\TestCase;
use Tests\Unit\Licensing\Concerns\GeneratesTestKeys;

/** ForkDetector does NOT pick the canonical branch (kernel feed() contract); it only reports equivocation evidence. */
class ForkDetectorTest extends TestCase
{
    use GeneratesTestKeys;

    private function event(int $sequence, string $commitment, ?string $prevHash, int $issueCounter = 1): IssuerEvent
    {
        $event = new IssuerEvent(
            networkId: 'dlabsos-production-v1', eventId: uniqid('ev-', true),
            issuerPubkey: $this->keypair(10)['public_hex'], issuerCertId: 'cert-1',
            sequence: $sequence, prevEventHash: $prevHash, issueCounter: $issueCounter,
            action: IssuerEvent::ACTION_ISSUE, licenseCommitment: $commitment,
            replacesCommitment: null, issuedAt: 2000, authorizationRefs: [],
        );

        return $event->withSignature($event->signWith($this->seed(10)));
    }

    public function test_linear_chain_without_fork_reports_nothing(): void
    {
        $e1 = $this->event(1, str_repeat('aa', 32), null);
        $e2 = $this->event(2, str_repeat('bb', 32), $e1->eventHash());

        $this->assertSame([], ForkDetector::detectIssuerForks([$e1, $e2]));
        $this->assertFalse(ForkDetector::hasFork(ForkDetector::detectIssuerForks([$e1, $e2])));
    }

    public function test_key_used_in_parallel_by_two_machines_yields_same_sequence_different_hash(): void
    {
        // Exactly the scenario from 25-reseller-delegation.md: machines A and B both issue sequence=18 with issue_counter=11 but different licenses.
        $genesis = $this->event(17, str_repeat('00', 32), null);

        $fromMachineA = $this->event(18, str_repeat('aa', 32), $genesis->eventHash(), issueCounter: 11);
        $fromMachineB = $this->event(18, str_repeat('bb', 32), $genesis->eventHash(), issueCounter: 11);

        $forks = ForkDetector::detectIssuerForks([$genesis, $fromMachineA, $fromMachineB]);

        $this->assertTrue(ForkDetector::hasFork($forks));
        $this->assertNotSame($fromMachineA->eventHash(), $fromMachineB->eventHash());
    }

    public function test_two_children_pointing_at_same_prev_hash_detected_as_fork(): void
    {
        $parent = $this->event(1, str_repeat('11', 32), null);

        $childA = $this->event(2, str_repeat('aa', 32), $parent->eventHash());
        $childB = $this->event(2, str_repeat('bb', 32), $parent->eventHash());

        $forks = ForkDetector::detectIssuerForks([$parent, $childA, $childB]);

        $this->assertTrue(ForkDetector::hasFork($forks));
        $types = array_column($forks, 'type');
        $this->assertContains('same_prev', $types);
    }

    public function test_fork_detector_never_picks_the_canonical_branch(): void
    {
        // Contract: detectIssuerForks() only reports EVIDENCE, not a winner; the caller (LicenseFold/ChainVerifier) decides.
        $parent = $this->event(1, str_repeat('11', 32), null);
        $childA = $this->event(2, str_repeat('aa', 32), $parent->eventHash());
        $childB = $this->event(2, str_repeat('bb', 32), $parent->eventHash());

        $forks = ForkDetector::detectIssuerForks([$parent, $childA, $childB]);

        foreach ($forks as $fork) {
            $this->assertArrayNotHasKey('winner', $fork);
            $this->assertArrayNotHasKey('canonical', $fork);
        }
    }
}
