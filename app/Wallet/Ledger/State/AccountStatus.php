<?php

namespace App\Wallet\Ledger\State;

/**
 * Status account di materialized state.
 *
 * `frozen_recovery_pending` dan `frozen_succession` dipisah dari `frozen` biasa
 * karena keduanya bukan sekadar "tidak bisa transaksi": `frozen_succession`
 * adalah **prasyarat** yang dicek aturan validasi #18(a) — account aktif tidak
 * pernah boleh jadi sumber `recovery_adjustment` suksesi. Kalau ketiganya
 * dilebur jadi satu nilai, penjaga itu kehilangan pegangan dan pemindahan
 * seluruh saldo tanpa tanda tangan holder cuma perlu account yang "kebetulan
 * beku".
 */
enum AccountStatus: string
{
    case Active = 'active';
    case Frozen = 'frozen';
    case FrozenRecoveryPending = 'frozen_recovery_pending';
    case FrozenSuccession = 'frozen_succession';
    case Closed = 'closed';

    public function canBeDebited(): bool
    {
        return $this === self::Active;
    }
}
