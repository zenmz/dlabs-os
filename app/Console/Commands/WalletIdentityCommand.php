<?php

namespace App\Console\Commands;

use App\Support\Canonical;
use Illuminate\Console\Command;

/**
 * Cetak identitas member node ini: `member_id` + pubkey Ed25519 dari seed di
 * konfigurasi.
 *
 * Yang dicetak **hanya pubkey**. Seed-nya tidak pernah muncul di keluaran mana
 * pun — keluaran command mudah tersalin ke tiket, log, dan riwayat shell, dan
 * kunci privat yang pernah masuk ke sana tak bisa ditarik kembali.
 */
class WalletIdentityCommand extends Command
{
    protected $signature = 'dwallet:identity';

    protected $description = 'Cetak member_id + pubkey identitas node ini (tanpa seed)';

    public function handle(): int
    {
        $seed = config('dwallet.member_identity_seed');

        if (! is_string($seed) || $seed === '') {
            $this->error('DWALLET_MEMBER_IDENTITY_SEED belum diisi — node ini belum punya identitas member.');

            return self::FAILURE;
        }

        $this->line(json_encode([
            'member_id' => config('dwallet.member_id'),
            'pool_id' => config('dwallet.pool_id'),
            'member_identity_pubkey' => Canonical::keypairFromSeed($seed)['public_hex'],
        ]));

        return self::SUCCESS;
    }
}
