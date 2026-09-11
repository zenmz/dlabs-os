<?php

namespace App\Wallet\Store\Models;

use App\Wallet\Ledger\LedgerFold;
use Illuminate\Database\Eloquent\Model;

/**
 * Cache materialized satu account — **bukan sumber kebenaran**.
 *
 * Sumber kebenarannya tetap chain: baris ini dapat dibangun ulang kapan saja
 * dengan mem-fold block ({@see LedgerFold}), dan
 * `accountStateRoot()` hasil rebuild wajib identik. Kalau baris ini pernah
 * dianggap otoritatif, satu penulisan yang meleset jadi permanen dan tak bisa
 * dibedakan dari saldo yang sah.
 */
class WalletAccountRecord extends Model
{
    protected $table = 'dwallet_accounts';

    protected $primaryKey = 'account_id';

    protected $keyType = 'string';

    public $incrementing = false;

    protected $fillable = [
        'account_id', 'pool_id', 'member_id', 'status', 'account_seq',
        'total_credits_fine_mg', 'total_debits_fine_mg', 'active_locks_fine_mg',
    ];

    /**
     * `fine_mg` di-cast `integer`, tak pernah `float`/`decimal`. Cast yang salah
     * di sini membatalkan seluruh penjagaan integer di lapisan PHP dalam satu
     * baris, dan gejalanya cuma selisih satu miligram jauh dari sebabnya.
     */
    protected function casts(): array
    {
        return [
            'account_seq' => 'integer',
            'total_credits_fine_mg' => 'integer',
            'total_debits_fine_mg' => 'integer',
            'active_locks_fine_mg' => 'integer',
        ];
    }
}
