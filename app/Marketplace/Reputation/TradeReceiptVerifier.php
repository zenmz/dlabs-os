<?php

namespace App\Marketplace\Reputation;

use App\Commerce\VerifyResult;
use App\Licensing\DomainSeparation;

/**
 * Verifikasi `TradeReceipt` — pure & fail-closed.
 *
 * Yang dibuktikan di sini cuma: objeknya utuh, penyaksinya memang pemegang
 * `witness_signer_pubkey`, dan (kalau ada) counter-signature memang dari pemegang
 * `subject_signer_pubkey`.
 *
 * Yang TIDAK dibuktikan, dan tak bisa: bahwa transaksinya benar-benar terjadi.
 * `order_ref_hash` hanya bisa dicocokkan oleh kedua pihak yang memegang order-nya;
 * bagi pihak ketiga, satu-satunya bukti "ini transaksi nyata" adalah kehadiran
 * counter-signature. Itulah kenapa receipt sepihak berbobot nol dalam skor
 * (38-reputation-and-trust-graph.md §2) — bukan karena isinya dicurigai palsu,
 * melainkan karena tak ada yang bisa memeriksanya.
 */
final class TradeReceiptVerifier
{
    public function verify(TradeReceipt $receipt): VerifyResult
    {
        if ($receipt->networkId !== DomainSeparation::NETWORK_ID) {
            return VerifyResult::invalid('network_id tidak dikenal.');
        }

        if ($receipt->schemaVersion !== DomainSeparation::SCHEMA_VERSION) {
            return VerifyResult::invalid('schema_version tidak dikenal.');
        }

        if (! in_array($receipt->outcome, TradeReceipt::KNOWN_OUTCOMES, true)) {
            return VerifyResult::invalid('outcome tidak dikenal: '.$receipt->outcome);
        }

        if (! in_array($receipt->role, ['buyer', 'seller'], true)) {
            return VerifyResult::invalid('role penyaksi tidak dikenal: '.$receipt->role);
        }

        if ($receipt->rating !== null
            && ($receipt->rating < ReputationLimits::RATING_MIN || $receipt->rating > ReputationLimits::RATING_MAX)) {
            return VerifyResult::invalid('rating di luar '.ReputationLimits::RATING_MIN.'..'.ReputationLimits::RATING_MAX.'.');
        }

        // Menilai diri sendiri adalah cara termurah mengarang reputasi.
        if ($receipt->subjectEndpointId === $receipt->witnessEndpointId
            || $receipt->subjectSignerPubkey === $receipt->witnessSignerPubkey) {
            return VerifyResult::invalid('Penyaksi dan pihak yang dinilai tak boleh sama.');
        }

        foreach (['order_ref_hash' => $receipt->orderRefHash, 'note_hash' => $receipt->noteHash] as $nama => $hash) {
            if ($hash !== null && ! $this->isHex64($hash)) {
                return VerifyResult::invalid("{$nama} bukan sha256 hex 64 karakter.");
            }
        }

        foreach (['witness_signer_pubkey' => $receipt->witnessSignerPubkey, 'subject_signer_pubkey' => $receipt->subjectSignerPubkey] as $nama => $pubkey) {
            if (! $this->isHex64($pubkey)) {
                return VerifyResult::invalid("{$nama} bukan pubkey hex 64 karakter.");
            }
        }

        if (! $receipt->signatureValidFor($receipt->signature, $receipt->witnessSignerPubkey)) {
            return VerifyResult::invalid('Signature penyaksi tidak valid.');
        }

        if ($receipt->isCountersigned()
            && ! $receipt->signatureValidFor((string) $receipt->counterSignature, $receipt->subjectSignerPubkey)) {
            return VerifyResult::invalid('Counter-signature tidak valid terhadap subject_signer_pubkey.');
        }

        return VerifyResult::ok();
    }

    private function isHex64(string $value): bool
    {
        return strlen($value) === 64 && ctype_xdigit($value);
    }
}
