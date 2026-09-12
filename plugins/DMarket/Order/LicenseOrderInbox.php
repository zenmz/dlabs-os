<?php

namespace App\Plugins\DMarket\Order;

use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderStatus;

/**
 * Sisi PEMBELI dari ujung transaksi vertikal lisensi: mencatat bahwa penjual
 * sudah menyetujui order, dan bahwa bundle-nya sudah benar-benar mendarat.
 *
 * Terpisah dari sisi penerbit (`LicenseOrderApproval` di paket penerbitan)
 * karena menerbitkan lisensi butuh kunci, cert, dan seluruh mesin penerbitan —
 * sementara MENERIMA lisensi tidak butuh satu pun di antaranya. Selama keduanya
 * satu kelas, App Store yang dikirim ke pembeli menuntut kelas penerbitan yang
 * tak pernah terpasang di mesinnya.
 */
final class LicenseOrderInbox
{
    /** Buyer menerima OrderApproved — dipanggil `LicenseOrderMailboxListener`. */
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

    /** Dipanggil `LicenseBundleMailboxListener` (Fase 4) setelah import sukses, via `LicensePayload::orderRefHash`. */
    public function markDelivered(string $orderId): void
    {
        $record = OrderRecords::find($orderId, 'buyer');
        if ($record === null || $record->status !== OrderStatus::Approved->value) {
            return;
        }
        $record->update(['status' => OrderStatus::Delivered->value]);
    }
}
