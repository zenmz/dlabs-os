<?php

namespace App\Wallet\Holder;

use App\Wallet\DomainSeparation;
use App\Wallet\SignedStruct;

/**
 * Bukti bahwa issuer benar-benar menerbitkan binding dan `account_open`
 * (12-wallet-creation.md §7).
 *
 * Wallet baru berpindah ke `active_zero_balance` setelah memverifikasi receipt
 * ini — **ack jaringan/relay saja tidak cukup**. Bedanya penting: ack cuma
 * berarti "pesanmu sampai", sedangkan yang perlu diketahui holder adalah
 * "account-mu sudah ada di ledger", dan di antara keduanya ada seluruh jalur
 * yang bisa gagal tanpa satu pun pesan error sampai kembali.
 */
final readonly class WalletActivationReceipt extends SignedStruct
{
    public function __construct(
        public string $requestId,
        public string $accountId,
        public string $memberId,
        public string $bindingCertRef,
        public string $accountOpenTxRef,
        public string $directoryCheckpointRef,
        public string $poolCheckpointRef,
        public int $issuedAt,
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_WALLET_ACTIVATION_RECEIPT;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            // `request_id` ikut ditandatangani supaya receipt yang dikembalikan
            // saat retry terbukti receipt untuk permintaan YANG SAMA — bukan
            // receipt lain milik account yang kebetulan sama.
            'request_id' => $this->requestId,
            'account_id' => $this->accountId,
            'member_id' => $this->memberId,
            'binding_cert_ref' => $this->bindingCertRef,
            'account_open_tx_ref' => $this->accountOpenTxRef,
            'directory_checkpoint_ref' => $this->directoryCheckpointRef,
            'pool_checkpoint_ref' => $this->poolCheckpointRef,
            'issued_at' => $this->issuedAt,
        ];
    }
}
