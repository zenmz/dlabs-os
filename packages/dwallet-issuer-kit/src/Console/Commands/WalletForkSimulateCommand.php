<?php

namespace DLabs\DWalletIssuerKit\Console\Commands;

use App\Wallet\Ledger\LedgerTransaction;
use App\Wallet\Store\BlockHydrator;
use DLabs\DWalletIssuerKit\Issuance\CrashPoint;
use DLabs\DWalletIssuerKit\IssuerContext;
use DLabs\DWalletIssuerKit\Store\Models\IssuedBlock;
use DLabs\DWalletIssuerKit\Store\Models\IssuedTransaction;
use Illuminate\Console\Command;

/**
 * Menerbitkan block KEDUA untuk `sequence` yang sudah terpakai — equivocation
 * issuer, disengaja.
 *
 * **Digerbangi `DWALLET_ALLOW_FORK_SIMULATION`**, sama alasannya dengan
 * {@see CrashPoint}: perilaku yang harus
 * dibuktikan di sini adalah perilaku node LAIN saat issuer berbohong, dan itu
 * tak bisa dibuktikan oleh issuer jujur yang menahan diri. Yang berbohong harus
 * benar-benar berbohong, dengan kode penerbitan yang sama.
 *
 * Block kedua sengaja **tidak** ditulis ke `dwallet_blocks`: tabel itu punya
 * `UNIQUE(issuer_id, ledger_epoch, sequence)` yang justru ada supaya issuer tak
 * mem-fork chain-nya sendiri. Yang diuji adalah sisi penerima, dan penerima
 * tidak peduli apa yang penerbitnya simpan.
 */
class WalletForkSimulateCommand extends Command
{
    public const string ENV_KEY = 'DWALLET_ALLOW_FORK_SIMULATION';

    protected $signature = 'dwallet:fork:simulate
        {--sequence= : sequence yang hendak di-fork (default: sequence terakhir)}
        {--peer=* : endpoint_id peer bootstrap}';

    protected $description = 'UJI SAJA — terbitkan block kedua untuk sequence yang sama (equivocation issuer)';

    public function handle(IssuerContext $issuer): int
    {
        if (getenv(self::ENV_KEY) !== '1') {
            $this->error(self::ENV_KEY.' tidak diaktifkan — command ini hanya untuk harness uji.');

            return self::FAILURE;
        }

        $query = IssuedBlock::query()->where('issuer_id', $issuer->issuerId());

        $original = $this->option('sequence') !== null
            ? $query->where('sequence', (int) $this->option('sequence'))->first()
            : $query->orderByDesc('sequence')->first();

        if ($original === null) {
            $this->error('Tak ada block untuk di-fork.');

            return self::FAILURE;
        }

        $header = $original->header;

        // Yang diubah cuma `created_at`: cukup untuk menghasilkan `block_hash`
        // yang berbeda, sekecil mungkin untuk sisanya. Fork yang isinya berbeda
        // jauh terlalu mudah dikenali — yang perlu diuji adalah dua block yang
        // sama-sama masuk akal.
        $header['created_at'] = $header['created_at'] + 1;

        // Body ASLI ikut dikirim, bukan body kosong. Tanpa itu penerima
        // menolak block ini karena `transactions_root` tak cocok isinya — dan
        // yang terbukti bukan fork-choice-nya melainkan pemeriksaan body, yang
        // sudah punya ujinya sendiri. Fork yang ingin diuji adalah dua block
        // yang KEDUANYA sah dan hanya bisa dibedakan oleh sikap terhadap
        // equivocation.
        $transactions = IssuedTransaction::query()
            ->where('block_hash', $original->block_hash)
            ->orderBy('position')
            ->get()
            ->map(fn (IssuedTransaction $tx) => LedgerTransaction::fromPayload($tx->payload))
            ->all();

        $twin = BlockHydrator::fromHeader($header, $transactions);

        $result = $issuer->publisher()->publishBlock($twin, $twin->signWith($issuer->seedHex()), $this->option('peer'));

        $this->warn("Fork diterbitkan untuk sequence {$twin->sequence}: {$twin->blockHash()} (asli {$original->block_hash}).");
        $this->line(json_encode($result));

        return self::SUCCESS;
    }
}
