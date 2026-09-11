<?php

namespace App\Licensing\Runtime\Trial;

use DLabs\DMarketLicensingKit\KeyVault\MachineId\MachineIdResolver;
use Illuminate\Database\QueryException;
use RuntimeException;

/**
 * Masa coba lokal — docs/10-planning/50-dmarket/50-license/50-runtime-enforcement.md
 * §Trial & §"Subscription time".
 *
 * **Kenapa MAC machine-id, bukan tanda tangan key panas.** Trial harus bisa
 * dievaluasi saat boot, di request mana pun, tanpa seorang pun mengetik
 * passphrase — dan seluruh key panas di repo ini terkunci passphrase. MAC ini
 * juga tak berpura-pura anti-root: dokumen sendiri menyebut trial sebagai batas
 * "DRM lunak" (user root bisa menambal verifier). Yang benar-benar ia beli:
 * menyalin `database.sqlite` ke mesin lain TIDAK ikut membawa sisa masa coba.
 *
 * **Yang TIDAK dilindungi, dan itu disengaja: penghapusan.** `DELETE FROM
 * license_trials`, `migrate:fresh`, atau memulihkan backup SQLite pra-trial
 * menghasilkan masa coba baru dengan MAC yang sepenuhnya sah — karena
 * pemeriksaannya cuma "adakah barisnya". MAC melindungi penyalinan dan
 * pengeditan, bukan penghapusan. Menutupnya menuntut tombstone di luar
 * `database.sqlite`, dan itu di luar batas "DRM lunak" yang dipilih dokumen.
 *
 * **Kenapa lama trial dari config server, bukan dari manifest paket.** Manifest
 * ikut di dalam paket yang dipasang user; kalau ia boleh menyebut lama trialnya
 * sendiri, paket mana pun bisa memberi dirinya trial abadi. Angka yang mengikat
 * karena itu tinggal di `config/licensing.php` (server), sementara manifest
 * hanya menyatakan BUTUH lisensi.
 */
final class TrialService
{
    /** Toleransi jam mundur sebelum dianggap mencurigakan (dokumen §"Subscription time"). */
    public const int CLOCK_TOLERANCE_SECONDS = 300;

    /** Batas atas dari dokumen §Trial: paket boleh menentukan 0-30 hari. */
    public const int MAX_TRIAL_DAYS = 30;

    /**
     * Jangan menulis baris tiap request cuma untuk memajukan high-water mark
     * beberapa detik. 60 detik jauh di bawah toleransi 5 menit, jadi ketelitian
     * deteksi jam mundur tak berubah.
     */
    private const int WATERMARK_WRITE_INTERVAL = 60;

    private ?string $machineKey = null;

    /** false = identitas mesin tak terbaca, jadi MAC apa pun pasti meleset. */
    private bool $machineIdTerbaca = true;

    /** Lama trial produk ini dalam hari; 0 = produk ini tak menawarkan trial sama sekali. */
    public function trialDaysFor(string $productId): int
    {
        $configured = config('licensing.trial_days.'.$productId, config('licensing.trial_days.default', 0));

        return max(0, min(self::MAX_TRIAL_DAYS, (int) $configured));
    }

    /**
     * Mulai trial kalau produk ini menawarkannya DAN belum pernah ada catatan.
     * Sengaja tak pernah dipanggil otomatis oleh verifier yang error — dokumen
     * §Trial: "Error verifier tidak otomatis memulai trial baru." Pemanggilnya
     * adalah gerbang yang baru saja menolak, sekali, sadar.
     */
    public function startIfEligible(string $productId, ?string $nodePubkey = null): TrialEvaluation
    {
        $existing = TrialRecord::find($productId);

        if ($existing !== null) {
            return $this->evaluate($productId);
        }

        $days = $this->trialDaysFor($productId);

        if ($days === 0) {
            return new TrialEvaluation(TrialState::None, null, null);
        }

        $now = time();
        $record = new TrialRecord([
            'product_id' => $productId,
            'node_pubkey' => $nodePubkey,
            'started_at' => $now,
            'expires_at' => $now + ($days * 86400),
            'last_seen_wall_clock' => $now,
        ]);
        $record->mac = $this->macFor($record);

        try {
            $record->save();
        } catch (QueryException) {
            // Dua permintaan gerbang bersamaan (klik ganda pada LicenseGate) sama-
            // sama melihat "belum ada trial" lalu sama-sama menyisipkan baris yang
            // primary key-nya sama. Yang kalah tak boleh melempar 500 — trialnya
            // sudah ada, tinggal dibaca.
            return $this->evaluate($productId);
        }

        return new TrialEvaluation(TrialState::Active, $record->started_at, $record->expires_at);
    }

    public function evaluate(string $productId): TrialEvaluation
    {
        $record = TrialRecord::find($productId);

        if ($record === null) {
            return new TrialEvaluation(TrialState::None, null, null);
        }

        if (! hash_equals($record->mac, $this->macFor($record))) {
            // Bedakan "MAC tak cocok" dari "identitas mesin tak terbaca". Kalau
            // machine-id gagal dibaca (mis. `ioreg` transien gagal), MAC apa pun
            // pasti meleset — melabelinya `tampered` berarti menuduh user
            // mengutak-atik database padahal yang rusak adalah pembacaan mesin.
            return new TrialEvaluation(
                $this->machineIdTerbaca ? TrialState::Tampered : TrialState::Unverifiable,
                $record->started_at,
                $record->expires_at,
            );
        }

        $now = time();
        $jamMundur = $now < $record->last_seen_wall_clock - self::CLOCK_TOLERANCE_SECONDS;

        // Waktu yang dipakai menghitung = yang TERTINGGI antara jam sekarang dan
        // jam tertinggi yang pernah dilihat.
        //
        // Ini menggantikan penolakan langsung saat jam mundur, dan lebih baik di
        // dua sisi sekaligus. Serangannya — memutar jam ke belakang untuk
        // memperpanjang masa coba — jadi sia-sia dengan sendirinya, karena
        // perhitungannya tetap memakai jam tertinggi. Sementara penolakan
        // langsung punya kegagalan yang tak bisa dipulihkan: satu lompatan jam
        // ke DEPAN (NTP kacau, VM di-resume, user menyetel tanggal) menyimpan
        // high-water mark di masa depan, dan begitu jamnya dikoreksi, masa coba
        // tertolak SELAMANYA tanpa jalan pulih selain membuka sqlite.
        //
        // Jam yang mundur tetap dilaporkan sebagai `clock_suspicious` supaya
        // layar bisa memberi tahu — cuma ia tak lagi jadi vonis.
        $efektif = max($now, $record->last_seen_wall_clock);

        if ($efektif >= $record->expires_at) {
            return new TrialEvaluation(TrialState::Expired, $record->started_at, $record->expires_at, $jamMundur);
        }

        $this->advanceWatermark($record, $now);

        return new TrialEvaluation(TrialState::Active, $record->started_at, $record->expires_at, $jamMundur);
    }

    private function advanceWatermark(TrialRecord $record, int $now): void
    {
        if ($now - $record->last_seen_wall_clock < self::WATERMARK_WRITE_INTERVAL) {
            return;
        }

        $record->last_seen_wall_clock = $now;
        $record->mac = $this->macFor($record);
        $record->save();
    }

    /**
     * MAC mengikat SELURUH field yang menentukan keputusan — termasuk
     * `last_seen_wall_clock`, kalau tidak high-water mark bisa dimundurkan
     * tanpa merusak MAC dan deteksi jam mundur jadi omong kosong.
     */
    private function macFor(TrialRecord $record): string
    {
        $canonical = implode('|', [
            $record->product_id,
            $record->node_pubkey ?? '',
            (int) $record->started_at,
            (int) $record->expires_at,
            (int) $record->last_seen_wall_clock,
        ]);

        return hash_hmac('sha256', $canonical, $this->machineKey());
    }

    private function machineKey(): string
    {
        if ($this->machineKey !== null) {
            return $this->machineKey;
        }

        try {
            $machineId = MachineIdResolver::normalizedId(MachineIdResolver::detect());
        } catch (RuntimeException) {
            // OS tak dikenal: jangan diam-diam memakai kunci kosong (itu bikin
            // MAC seragam lintas mesin dan trial jadi bisa disalin). Lebih baik
            // kunci yang tak akan pernah cocok -> semua trial jadi `tampered`,
            // fail-closed dan kelihatan.
            $machineId = 'machine-id-tak-terdeteksi:'.bin2hex(random_bytes(16));
            $this->machineIdTerbaca = false;
        }

        return $this->machineKey = hash('sha256', 'dlabsos.license.trial|'.$machineId);
    }
}
