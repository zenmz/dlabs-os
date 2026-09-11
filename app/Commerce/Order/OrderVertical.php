<?php

namespace App\Commerce\Order;

/**
 * Vertikal transaksi — menentukan bagaimana order BERAKHIR
 * (docs/10-planning/50-dmarket/02-ecosystem-concept.md).
 *
 * Tiga langkah pertama (`Request → Accepted → PaymentReported`) sama untuk
 * semuanya; yang berbeda cuma ujungnya: lisensi menerbitkan `IssuerEvent` +
 * `LicenseBundle`, barang fisik menerbitkan bukti serah-terima.
 *
 * Enum ini yang membuat perbedaan itu STRUKTURAL, bukan urusan `if` di dalam satu
 * alur: peta transisi `OrderStateMachine` dipilih dari sini, sehingga order barang
 * fisik tak punya jalan menuju `approved` sama sekali.
 */
enum OrderVertical: string
{
    /** Lisensi perangkat lunak DLabs — berakhir di entitlement. */
    case License = 'license';

    /** Barang fisik antar peer — berakhir di bukti serah-terima (state-nya menyusul di M3). */
    case Marketplace = 'marketplace';
}
