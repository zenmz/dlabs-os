<?php

namespace App\Plugins\DMarket\Order;

use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderStatus;

/** Buyer side of the license order: separate from issuance so receiving a license needs no issuance classes. */
final class LicenseOrderInbox
{
    /** Called by `LicenseOrderMailboxListener`. */
    public function ingestApproved(array $approvedArray): void
    {
        $record = OrderRecords::find($approvedArray['order_id'], 'buyer');
        if ($record === null || $record->status !== OrderStatus::PaymentReported->value) {
            return;
        }

        $record->update([
            'status' => OrderStatus::Approved->value,
            'approved_json' => $approvedArray,
            'license_id' => $approvedArray['license_id'],
            'license_event_hash' => $approvedArray['license_event_hash'],
        ]);
    }

    /** Called by `LicenseBundleMailboxListener` after a successful import, via `LicensePayload::orderRefHash`. */
    public function markDelivered(string $orderId): void
    {
        $record = OrderRecords::find($orderId, 'buyer');
        if ($record === null || $record->status !== OrderStatus::Approved->value) {
            return;
        }
        $record->update(['status' => OrderStatus::Delivered->value]);
    }
}
