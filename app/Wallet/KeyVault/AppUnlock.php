<?php

namespace App\Wallet\KeyVault;

/**
 * Lapisan `locked → unlocked → lockout` (12-wallet-creation.md §App unlock) —
 * **terpisah** dari passphrase enkripsi bundle, dan itu pokoknya: enkripsi
 * melindungi kunci saat file dicuri, app unlock melindungi saat device-nya
 * sendiri menyala dan dipinjam sebentar. Yang satu tidak menggantikan yang lain.
 *
 * Fungsi murni terhadap `$now` yang disuntikkan — tidak pernah membaca jam
 * sendiri. Dengan begitu idle-timeout dan cooldown bisa diuji tanpa `sleep`,
 * dan test yang menunggu jam berjalan adalah test yang cepat atau lambat
 * berkedip.
 *
 * **Lockout menaik, bukan wipe.** DWallet sengaja tidak memilih
 * wipe-after-N-attempts seperti sebagian wallet crypto murni: recovery quorum
 * sudah jadi fallback resmi, jadi wipe agresif cuma menambah cara kehilangan
 * akses tanpa menaikkan keamanan riil.
 *
 * **Batas yang jujur:** yang ditegakkan di sini state machine-nya. "Layar wallet
 * tidak tampil sebelum unlock" adalah kewajiban UI, dan UI-nya belum ada — jadi
 * bagian itu belum bisa diklaim terbukti.
 */
final readonly class AppUnlock
{
    /** Cooldown menaik per blok kegagalan, dalam detik. Sesudah yang terakhir, nilainya bertahan. */
    public const array COOLDOWN_LADDER = [30, 60, 300, 900, 3_600];

    public const int DEFAULT_MAX_ATTEMPTS = 5;

    public const int DEFAULT_IDLE_TIMEOUT_SECONDS = 300;

    public function __construct(
        public AppUnlockState $state,
        public int $failedAttempts,
        public int $lastActivityAt,
        public int $lockoutUntil,
        public int $lockoutRung,
    ) {}

    public static function initial(): self
    {
        return new self(AppUnlockState::Locked, 0, 0, 0, 0);
    }

    /**
     * Keadaan yang BERLAKU pada `$now` — bukan yang terakhir disimpan.
     *
     * Dipisah dari `state` mentah karena idle timeout dan berakhirnya cooldown
     * adalah peristiwa yang lewat begitu saja tanpa ada yang memanggil apa pun;
     * kalau `state` dibaca langsung, sesi yang ditinggal semalam masih terbaca
     * `unlocked` sampai ada yang kebetulan menyentuhnya.
     */
    public function effectiveState(int $now, int $idleTimeoutSeconds = self::DEFAULT_IDLE_TIMEOUT_SECONDS): AppUnlockState
    {
        if ($this->state === AppUnlockState::Lockout) {
            return $now >= $this->lockoutUntil ? AppUnlockState::Locked : AppUnlockState::Lockout;
        }

        if ($this->state === AppUnlockState::Unlocked && $now - $this->lastActivityAt >= $idleTimeoutSeconds) {
            return AppUnlockState::Locked;
        }

        return $this->state;
    }

    public function attempt(bool $correct, int $now, int $maxAttempts = self::DEFAULT_MAX_ATTEMPTS): self
    {
        if ($this->effectiveState($now) === AppUnlockState::Lockout) {
            // Percobaan selama cooldown tidak dihitung dan tidak memperpanjang —
            // kalau ia memperpanjang, penyerang bisa mengunci holder dari
            // wallet-nya sendiri hanya dengan terus menebak.
            return $this;
        }

        if ($correct) {
            return new self(AppUnlockState::Unlocked, 0, $now, 0, 0);
        }

        $failed = $this->failedAttempts + 1;

        if ($failed < $maxAttempts) {
            return new self(AppUnlockState::Locked, $failed, $this->lastActivityAt, 0, $this->lockoutRung);
        }

        $rung = min($this->lockoutRung, count(self::COOLDOWN_LADDER) - 1);

        return new self(
            AppUnlockState::Lockout,
            0,
            $this->lastActivityAt,
            $now + self::COOLDOWN_LADDER[$rung],
            min($this->lockoutRung + 1, count(self::COOLDOWN_LADDER) - 1),
        );
    }

    /** Aktivitas holder menggeser tenggat idle — tanpa ini, sesi terkunci di tengah pemakaian. */
    public function touch(int $now): self
    {
        if ($this->effectiveState($now) !== AppUnlockState::Unlocked) {
            return $this;
        }

        return new self($this->state, $this->failedAttempts, $now, $this->lockoutUntil, $this->lockoutRung);
    }

    /** Lock manual atau app masuk background. */
    public function lock(): self
    {
        if ($this->state === AppUnlockState::Lockout) {
            return $this;
        }

        return new self(AppUnlockState::Locked, $this->failedAttempts, $this->lastActivityAt, 0, $this->lockoutRung);
    }

    public function cooldownRemaining(int $now): int
    {
        return max(0, $this->lockoutUntil - $now);
    }
}
