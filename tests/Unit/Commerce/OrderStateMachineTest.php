<?php

namespace Tests\Unit\Commerce;

use App\Commerce\Order\OrderStateMachine;
use App\Commerce\Order\OrderStatus;
use App\Commerce\Order\OrderVertical;
use PHPUnit\Framework\Attributes\DataProvider;
use RuntimeException;
use Tests\TestCase;

class OrderStateMachineTest extends TestCase
{
    /** @return array<string, array{0: OrderStatus, 1: OrderStatus}> */
    public static function legalTransitions(): array
    {
        return [
            'submitted->accepted' => [OrderStatus::Submitted, OrderStatus::Accepted],
            'submitted->rejected' => [OrderStatus::Submitted, OrderStatus::Rejected],
            'submitted->cancelled' => [OrderStatus::Submitted, OrderStatus::Cancelled],
            'accepted->payment_reported' => [OrderStatus::Accepted, OrderStatus::PaymentReported],
            'accepted->expired' => [OrderStatus::Accepted, OrderStatus::Expired],
            'payment_reported->approved' => [OrderStatus::PaymentReported, OrderStatus::Approved],
            'payment_reported->payment_problem' => [OrderStatus::PaymentReported, OrderStatus::PaymentProblem],
            'payment_problem->payment_reported' => [OrderStatus::PaymentProblem, OrderStatus::PaymentReported],
            'approved->delivered' => [OrderStatus::Approved, OrderStatus::Delivered],
        ];
    }

    #[DataProvider('legalTransitions')]
    public function test_legal_transition_is_accepted(OrderStatus $from, OrderStatus $to): void
    {
        $license = OrderStateMachine::for(OrderVertical::License);

        $this->assertTrue($license->allows($from, $to));
        $license->assertAllows($from, $to); // tak boleh throw
        $this->assertTrue(true);
    }

    /** @return array<string, array{0: OrderStatus, 1: OrderStatus}> */
    public static function illegalTransitions(): array
    {
        return [
            'submitted->approved (lompat)' => [OrderStatus::Submitted, OrderStatus::Approved],
            'submitted->payment_reported (lompat)' => [OrderStatus::Submitted, OrderStatus::PaymentReported],
            'accepted->approved (skip payment_reported)' => [OrderStatus::Accepted, OrderStatus::Approved],
            'approved->approved (idempotency is not here but in LicenseOrderApproval)' => [OrderStatus::Approved, OrderStatus::Approved],
            'rejected->accepted (terminal)' => [OrderStatus::Rejected, OrderStatus::Accepted],
            'delivered->approved (terminal)' => [OrderStatus::Delivered, OrderStatus::Approved],
            'cancelled->submitted (terminal)' => [OrderStatus::Cancelled, OrderStatus::Submitted],
        ];
    }

    #[DataProvider('illegalTransitions')]
    public function test_illegal_transition_is_rejected(OrderStatus $from, OrderStatus $to): void
    {
        $license = OrderStateMachine::for(OrderVertical::License);

        $this->assertFalse($license->allows($from, $to));
        $this->expectException(RuntimeException::class);
        $license->assertAllows($from, $to);
    }

    // Vertical split (M0): why this state machine is per-vertical

    /** @return array<string, array{0: OrderStatus, 1: OrderStatus}> */
    public static function sharedTransitions(): array
    {
        return [
            'submitted->accepted' => [OrderStatus::Submitted, OrderStatus::Accepted],
            'submitted->cancelled' => [OrderStatus::Submitted, OrderStatus::Cancelled],
            'accepted->payment_reported' => [OrderStatus::Accepted, OrderStatus::PaymentReported],
            'payment_reported->payment_problem' => [OrderStatus::PaymentReported, OrderStatus::PaymentProblem],
        ];
    }

    #[DataProvider('sharedTransitions')]
    public function test_first_three_steps_apply_in_both_verticals(OrderStatus $from, OrderStatus $to): void
    {
        $this->assertTrue(OrderStateMachine::for(OrderVertical::License)->allows($from, $to));
        $this->assertTrue(OrderStateMachine::for(OrderVertical::Marketplace)->allows($from, $to));
    }

    public function test_marketplace_has_no_path_to_approved(): void
    {
        $marketplace = OrderStateMachine::for(OrderVertical::Marketplace);

        // This makes "a physical-goods order cannot trigger license issuance" a structural property, not caller discipline.
        $this->assertFalse($marketplace->allows(OrderStatus::PaymentReported, OrderStatus::Approved));
        $this->assertFalse($marketplace->allows(OrderStatus::Approved, OrderStatus::Delivered));

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/vertical marketplace/');
        $marketplace->assertAllows(OrderStatus::PaymentReported, OrderStatus::Approved);
    }

    public function test_license_still_has_path_to_approved(): void
    {
        $license = OrderStateMachine::for(OrderVertical::License);

        $this->assertTrue($license->allows(OrderStatus::PaymentReported, OrderStatus::Approved));
        $this->assertTrue($license->allows(OrderStatus::Approved, OrderStatus::Delivered));
    }
}
