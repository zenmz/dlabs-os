<?php

namespace App\Marketplace\Store;

use App\Licensing\Store\IngestResult;
use App\Marketplace\Reputation\TradeReceipt;
use App\Marketplace\Reputation\TradeReceiptVerifier;
use App\Services\P2pService;
use Throwable;

/**
 * Ingest kesaksian transaksi — verifikasi sebelum persist, dengan gerbang
 * anti-banjir yang sama semangatnya dengan listing (M1): objek yang tak ada
 * hubungannya dengan node ini tak disimpan, walau kriptografinya sah.
 *
 * Yang diterima hanya kesaksian yang: melibatkan node ini sendiri (sebagai penyaksi
 * atau yang dinilai), ATAU penyaksinya diikuti, ATAU pihak yang dinilainya diikuti.
 * Tanpa gerbang ini, siapa pun bisa menimbun store node ini dengan kesaksian antar
 * orang asing — dan kesaksian antar orang asing memang berbobot ~0 dalam skor, jadi
 * menyimpannya cuma ongkos tanpa manfaat.
 */
final class ReputationIngestPipeline
{
    public function __construct(
        private readonly TradeReceiptVerifier $verifier,
        private readonly MerchantSubscriptions $subscriptions,
        private readonly ReputationStore $store,
        private readonly P2pService $p2p,
    ) {}

    public function ingest(TradeReceipt $receipt, int $now): IngestResult
    {
        $contentHash = $receipt->contentHash();

        if (! $this->relevan($receipt)) {
            return IngestResult::invalid('Kesaksian ini tak berhubungan dengan node ini — tak disimpan.');
        }

        $result = $this->verifier->verify($receipt);
        if (! $result->valid) {
            return IngestResult::invalid($result->reason ?? 'Kesaksian ditolak verifier.');
        }

        $existing = $this->store->byContentHash($contentHash);
        if ($existing !== null && ($existing->has_countersignature || ! $receipt->isCountersigned())) {
            return IngestResult::duplicate($contentHash);
        }

        // `put()` juga menutup kasus penyaksi yang mencoba bersaksi dua kali atas
        // satu transaksi (unique order_ref_hash + witness).
        if (! $this->store->put($receipt, $now, $receipt->isCountersigned() ? null : $now)) {
            return IngestResult::invalid('Penyaksi ini sudah punya kesaksian untuk transaksi tersebut.');
        }

        return IngestResult::valid($contentHash);
    }

    private function relevan(TradeReceipt $receipt): bool
    {
        try {
            $self = $this->p2p->endpointId();
        } catch (Throwable) {
            $self = '';
        }

        return $receipt->witnessEndpointId === $self
            || $receipt->subjectEndpointId === $self
            || $this->subscriptions->isFollowing($receipt->witnessEndpointId)
            || $this->subscriptions->isFollowing($receipt->subjectEndpointId);
    }
}
