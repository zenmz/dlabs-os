<?php

namespace App\Wallet\Transport;

use App\Wallet\Cert\MembershipCert;
use App\Wallet\Ledger\Fork\CanonicalView;
use App\Wallet\Ledger\State\AccountState;
use App\Wallet\Ledger\State\AccountStatus;

/**
 * Boleh atau tidak saldo ini dibelanjakan — dan kalau tidak, **kenapa**.
 *
 * Tiga alasan, semuanya fail-closed, semuanya dari sumber yang berbeda:
 * `stale` dari {@see FreshnessGate} (aku mungkin ketinggalan), `forked` dari
 * fork-choice (aku tahu ada dua kebenaran yang bertentangan), `frozen` dari
 * state akun itu sendiri.
 *
 * **Batas yang jujur:** jalur commit transaksi baru lahir di F5, jadi hari ini
 * gerbang ini dipakai di jalur BACA — endpoint saldo melaporkan `spendable`
 * dan alasannya, dan layar holder menampilkannya. Itu sudah menutup separuh
 * kriteria yang penting ("node stale tidak menampilkan saldo lama seolah
 * mutakhir"), tapi ia belum menahan sebuah spend, karena belum ada spend untuk
 * ditahan. Klaim "spend ditahan" baru boleh ditulis saat pemanggilnya ada di
 * jalur commit — pelajaran A1–A5: mekanisme tanpa pemanggil bukan penegakan.
 */
final readonly class SpendGate
{
    public const string REASON_STALE = 'stale';

    public const string REASON_FORKED = 'forked';

    public const string REASON_FROZEN = 'frozen';

    public const string REASON_INCOMPLETE = 'incomplete_chain';

    public const string REASON_UNKNOWN_ACCOUNT = 'unknown_account';

    /**
     * Sumbu kedua yang fail-closed, terpisah dari status akun: member yang
     * `suspended`/`exited` tak boleh bertransaksi walau akunnya sendiri
     * `active`. Dua sumbu karena keduanya bisa berubah sendiri-sendiri —
     * membekukan akun tidak mencabut keanggotaan, dan menskors member tidak
     * membekukan akunnya. Menggabungkannya jadi satu status berarti salah satu
     * perubahan itu diam-diam menimpa yang lain.
     */
    public const string REASON_MEMBER_NOT_ACTIVE = 'member_not_active';

    public function __construct(
        public bool $spendable,
        public ?string $reason = null,
    ) {}

    public static function evaluate(?AccountState $account, CanonicalView $view, bool $stale, ?MembershipCert $membership = null): self
    {
        if ($stale) {
            return new self(false, self::REASON_STALE);
        }

        if ($view->isForked()) {
            return new self(false, self::REASON_FORKED);
        }

        if (! $view->isComplete()) {
            return new self(false, self::REASON_INCOMPLETE);
        }

        if ($account === null) {
            return new self(false, self::REASON_UNKNOWN_ACCOUNT);
        }

        if ($account->status !== AccountStatus::Active) {
            return new self(false, self::REASON_FROZEN);
        }

        if ($membership !== null && ! $membership->canTransact()) {
            return new self(false, self::REASON_MEMBER_NOT_ACTIVE);
        }

        return new self(true);
    }
}
