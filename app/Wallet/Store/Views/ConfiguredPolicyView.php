<?php

namespace App\Wallet\Store\Views;

use App\Wallet\Ledger\SettlementCommit;
use App\Wallet\Ledger\Validation\PolicyView;

/**
 * Policy bundle yang dikenal node ini, dari konfigurasi.
 *
 * Bentuk lengkapnya — `DlabsFeePolicy` ber-versi, `max_delta_bps`,
 * `effective_not_before`, `monitor_signature` — lahir di F5. Yang dibutuhkan
 * aturan #11 sekarang cuma dua hal: apakah hash bundle-nya dikenal, dan mode
 * settlement mana yang berlaku. Menuliskannya dari config membuat node di
 * harness bisa sepakat tanpa harus menunggu mesin policy yang belum ada, dan
 * ketidaksepakatan tetap terlihat (hash yang tak dikenal = block ditolak),
 * bukan diam.
 */
final class ConfiguredPolicyView implements PolicyView
{
    public function __construct(
        private readonly string $policyBundleHash,
        private readonly string $settlementMode = SettlementCommit::MODE_ASSET_CREDIT,
    ) {}

    public function available(string $policyBundleHash): bool
    {
        return hash_equals($this->policyBundleHash, $policyBundleHash);
    }

    public function settlementModeFor(string $policyBundleHash): ?string
    {
        return $this->available($policyBundleHash) ? $this->settlementMode : null;
    }
}
