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
    public function test_transisi_legal_diterima(OrderStatus $from, OrderStatus $to): void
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
            'approved->approved (bukan idempotency di sini, di LicenseOrderApproval)' => [OrderStatus::Approved, OrderStatus::Approved],
            'rejected->accepted (terminal)' => [OrderStatus::Rejected, OrderStatus::Accepted],
            'delivered->approved (terminal)' => [OrderStatus::Delivered, OrderStatus::Approved],
            'cancelled->submitted (terminal)' => [OrderStatus::Cancelled, OrderStatus::Submitted],
        ];
    }

    #[DataProvider('illegalTransitions')]
    public function test_transisi_ilegal_ditolak(OrderStatus $from, OrderStatus $to): void
    {
        $license = OrderStateMachine::for(OrderVertical::License);

        $this->assertFalse($license->allows($from, $to));
        $this->expectException(RuntimeException::class);
        $license->assertAllows($from, $to);
    }

    // -----------------------------------------------------------------
    // Pemisahan vertikal (M0) — alasan state machine ini jadi per-vertikal
    // -----------------------------------------------------------------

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
    public function test_tiga_langkah_pertama_berlaku_di_kedua_vertikal(OrderStatus $from, OrderStatus $to): void
    {
        $this->assertTrue(OrderStateMachine::for(OrderVertical::License)->allows($from, $to));
        $this->assertTrue(OrderStateMachine::for(OrderVertical::Marketplace)->allows($from, $to));
    }

    public function test_marketplace_tak_punya_jalan_menuju_approved(): void
    {
        $marketplace = OrderStateMachine::for(OrderVertical::Marketplace);

        // Inilah yang membuat "order barang fisik tak bisa memicu penerbitan lisensi"
        // jadi properti struktural, bukan janji yang dijaga kedisiplinan pemanggil.
        $this->assertFalse($marketplace->allows(OrderStatus::PaymentReported, OrderStatus::Approved));
        $this->assertFalse($marketplace->allows(OrderStatus::Approved, OrderStatus::Delivered));

        $this->expectException(RuntimeException::class);
        $this->expectExceptionMessageMatches('/vertikal marketplace/');
        $marketplace->assertAllows(OrderStatus::PaymentReported, OrderStatus::Approved);
    }

    public function test_lisensi_tetap_punya_jalan_menuju_approved(): void
    {
        $license = OrderStateMachine::for(OrderVertical::License);

        $this->assertTrue($license->allows(OrderStatus::PaymentReported, OrderStatus::Approved));
        $this->assertTrue($license->allows(OrderStatus::Approved, OrderStatus::Delivered));
    }
}
