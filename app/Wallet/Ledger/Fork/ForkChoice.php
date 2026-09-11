<?php

namespace App\Wallet\Ledger\Fork;

use App\Wallet\Ledger\PoolBlock;

/**
 * Memilih pandangan canonical dari kumpulan block yang didengar — pekerjaan
 * yang kernel **sengaja** tidak lakukan (`50-feed.md`: kernel menyimpan kedua
 * cabang dan menyerahkan fork-choice ke plugin).
 *
 * **Aturannya sengaja bukan "pilih cabang terpanjang".** Aturan terpanjang
 * masuk akal di sistem proof-of-work, di mana panjang berarti biaya. Di sini
 * chain ditandatangani satu issuer: kalau ada dua cabang, salah satunya
 * dibuat oleh issuer yang sama, artinya issuer-nya ber-equivocation — dan
 * memanjangkan cabang pilihannya tidak memerlukan biaya apa pun. Memilih yang
 * terpanjang berarti memberi penyerang kendali penuh atas pilihan kita.
 *
 * Jadi begitu dua block berbeda mengklaim `(epoch, sequence)` yang sama, **tak
 * satu pun cabang dianggap final dari titik itu ke depan**. State canonical
 * berhenti di block terakhir yang tak ambigu; saldo tetap terbaca sampai sana,
 * dan spend fail-closed. Kedua cabang tetap tersimpan — itu bahan
 * `fork_evidence` untuk slash di F6.
 *
 * Urutan dihitung dari **field signed domain** (`ledger_epoch`, `sequence`,
 * `prev_block_hash`), bukan dari `seq` kernel. Keduanya berjalan seiring tapi
 * bukan hal yang sama, dan `seq` kernel ditentukan lapisan yang tidak tahu
 * domainnya.
 */
final class ForkChoice
{
    /**
     * @param  array<string, PoolBlock>  $blocksByHash  block_hash → header+body
     */
    public static function compute(array $blocksByHash): CanonicalView
    {
        if ($blocksByHash === []) {
            return new CanonicalView([], CanonicalView::STOP_HEAD);
        }

        /** @var array<string, array<string, PoolBlock>> $bySlot "epoch:sequence" → hash → block */
        $bySlot = [];
        foreach ($blocksByHash as $hash => $block) {
            $bySlot[self::slot($block->ledgerEpoch, $block->sequence)][$hash] = $block;
        }

        $slots = array_keys($bySlot);
        usort($slots, self::compareSlots(...));

        $chain = [];
        $prevHash = null;

        foreach ($slots as $i => $slot) {
            $candidates = $bySlot[$slot];

            if (count($candidates) > 1) {
                return new CanonicalView(
                    $chain,
                    CanonicalView::STOP_FORK,
                    self::sequenceOf($slot),
                    [$slot => array_keys($candidates)],
                );
            }

            $hash = array_key_first($candidates);
            $block = $candidates[$hash];

            // Slot yang melompat = ada block yang belum kita dengar. Berhenti,
            // jangan lompati: melipat block yang sequence-nya melompat berarti
            // menerapkan transaksi tanpa pendahulunya, dan hasilnya state yang
            // salah TANPA satu pun error — kelas cacat yang paling mahal di sini.
            if ($i > 0 && ! self::contiguous($slots[$i - 1], $slot)) {
                return new CanonicalView($chain, CanonicalView::STOP_GAP, self::sequenceOf($slot));
            }

            // Tautan `prev_block_hash` diperiksa terpisah dari kontinuitas
            // sequence: sequence yang berurutan tapi menunjuk induk yang salah
            // adalah chain yang berbeda, bukan chain yang sama dengan nomor yang
            // rapi.
            if ($block->prevBlockHash !== $prevHash) {
                return new CanonicalView($chain, CanonicalView::STOP_BROKEN_LINK, $block->sequence);
            }

            $chain[] = $block;
            $prevHash = $hash;
        }

        return new CanonicalView($chain, CanonicalView::STOP_HEAD, $prevHash === null ? null : self::sequenceOf(end($slots)));
    }

    /**
     * Seluruh slot yang punya lebih dari satu cabang — bahan `fork_evidence` (F6).
     *
     * @param  array<string, PoolBlock>  $blocksByHash
     * @return array<string, list<string>>
     */
    public static function forkedSlots(array $blocksByHash): array
    {
        $bySlot = [];
        foreach ($blocksByHash as $hash => $block) {
            $bySlot[self::slot($block->ledgerEpoch, $block->sequence)][] = $hash;
        }

        return array_filter($bySlot, fn (array $hashes) => count($hashes) > 1);
    }

    private static function slot(int $epoch, int $sequence): string
    {
        return $epoch.':'.$sequence;
    }

    private static function sequenceOf(string $slot): int
    {
        return (int) explode(':', $slot)[1];
    }

    private static function epochOf(string $slot): int
    {
        return (int) explode(':', $slot)[0];
    }

    private static function compareSlots(string $a, string $b): int
    {
        return [self::epochOf($a), self::sequenceOf($a)] <=> [self::epochOf($b), self::sequenceOf($b)];
    }

    /**
     * Dua slot bersebelahan: sequence naik satu di epoch yang sama, atau epoch
     * naik (epoch baru memulai penomorannya sendiri).
     */
    private static function contiguous(string $prev, string $next): bool
    {
        if (self::epochOf($prev) !== self::epochOf($next)) {
            return self::epochOf($next) > self::epochOf($prev);
        }

        return self::sequenceOf($next) === self::sequenceOf($prev) + 1;
    }
}
