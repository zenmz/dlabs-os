<?php

namespace App\Wallet\Ledger\Validation;

/**
 * Hasil satu aturan. **`NotEnforced` bukan nilai ketiga dari lulus** — ia status
 * tersendiri yang wajib dilaporkan, dan himpunannya diuji sebagai konstanta di
 * `NotEnforcedRulesTest`.
 *
 * Sebabnya kelas cacat, bukan kerapian: aturan yang dilewati tidak menimbulkan
 * error di sisi mana pun. Node yang melewatinya dan node yang menegakkannya
 * sama-sama diam, sampai suatu hari yang satu menerima block yang ditolak yang
 * lain — dan sejak itu keduanya punya saldo berbeda untuk chain yang identik.
 */
enum RuleOutcome: string
{
    case Pass = 'pass';
    case Fail = 'fail';
    case NotEnforced = 'not_enforced';
}
