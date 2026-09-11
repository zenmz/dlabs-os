<?php

namespace App\Wallet\Ledger\Validation;

/**
 * Ketersediaan policy bundle dan mode settlement fee yang berlaku.
 *
 * Mode-nya datang dari sini, bukan dari transaksi, dan itu yang membuat aturan
 * #11 bisa menegakkan **exactly-one**: kalau transaksi boleh menyatakan sendiri
 * mode-nya, ia tinggal menyebut mode yang cocok dengan kanal fee yang sedang
 * dipakainya, dan pemeriksaan double-charge jadi tautologi.
 */
interface PolicyView
{
    public function available(string $policyBundleHash): bool;

    /** Salah satu konstanta `SettlementCommit::MODE_*`, atau null kalau policy tak dikenal. */
    public function settlementModeFor(string $policyBundleHash): ?string;
}
