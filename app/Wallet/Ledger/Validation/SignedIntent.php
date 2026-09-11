<?php

namespace App\Wallet\Ledger\Validation;

use App\Wallet\Cert\WalletBindingCert;
use App\Wallet\Ledger\TransactionIntent;

/**
 * `TransactionIntent` **beserta signature holdernya**.
 *
 * Signature-nya ikut karena tanpa itu aturan #5 hanya memeriksa bahwa ada baris
 * intent tersimpan di suatu tempat — dan yang menyimpannya adalah issuer, pihak
 * yang persis ingin dibatasi aturan itu. Yang membuat #5 punya arti adalah
 * verifikasi kriptografis terhadap `active_spend_pubkey` **dari binding**, bukan
 * dari pubkey yang dibawa intent itu sendiri: intent yang menyebut pubkey-nya
 * sendiri lalu diverifikasi dengan pubkey itu akan selalu lolos, siapa pun yang
 * menandatanganinya.
 */
final readonly class SignedIntent
{
    public function __construct(
        public TransactionIntent $intent,
        public string $holderSignature,
    ) {}

    public function signedByHolderOf(WalletBindingCert $binding): bool
    {
        return $this->intent->signatureValidFor($this->holderSignature, $binding->activeSpendPubkey);
    }
}
