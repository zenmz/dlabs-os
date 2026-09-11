<?php

namespace App\Marketplace\Reputation;

use App\Commerce\Order\Models\OrderRecord;
use App\Commerce\Order\OrderMessenger;
use App\Commerce\Order\OrderRecords;
use App\Commerce\Order\OrderStatus;
use App\Commerce\Order\OrderVertical;
use App\Commerce\SigningKey;
use App\Licensing\Canonical;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\IngestOutcome;
use App\Marketplace\Listing\ListingTopic;
use App\Marketplace\Order\ListingOrderRequest;
use App\Marketplace\Store\ListingStore;
use App\Marketplace\Store\ReputationIngestPipeline;
use App\Marketplace\Store\ReputationStore;
use App\Services\P2pService;
use Illuminate\Support\Str;
use RuntimeException;
use Throwable;

/**
 * Penerbitan & pengakuan kesaksian transaksi (M4).
 *
 * Alurnya sengaja dua langkah dan **eksplisit di kedua sisi**: penyaksi menerbitkan,
 * pihak yang dinilai ikut menandatangani. Countersign bukan formalitas yang boleh
 * otomatis — ia pengakuan "transaksi ini memang terjadi denganku", dan pengakuan
 * yang diberikan mesin tanpa manusia melihatnya tak bernilai apa-apa.
 *
 * Batas yang diterima terbuka: pihak yang dinilai bisa menolak menandatangani
 * kesaksian buruk. Sistem tak memaksanya. Yang dilakukan sistem cuma tak
 * menyembunyikan penolakan itu — receipt sepihak tetap tersimpan sebagai klaim, dan
 * setelah masa tenggang ia terbaca "lawan tak menanggapi".
 *
 * Penyebaran ke DUA feed: penyaksi menerbitkan ke feed-nya sendiri (supaya pihak
 * yang dinilai tak jadi kurator penilaian atas dirinya), dan pihak yang dinilai
 * menerbitkan versi ber-dua-tanda-tangan ke feed-nya (supaya penemuannya mudah).
 * Objeknya content-addressed, jadi yang mengikuti keduanya tetap melihat satu.
 */
final class ReputationService
{
    public function __construct(
        private readonly OrderMessenger $messenger,
        private readonly ReputationStore $store,
        private readonly ReputationIngestPipeline $pipeline,
        private readonly ListingStore $listings,
        private readonly P2pService $p2p,
    ) {}

    // ---------------------------------------------------------------
    // Penyaksi
    // ---------------------------------------------------------------

    public function issue(
        string $orderId,
        string $outcome,
        ?int $rating,
        ?string $noteText,
        SigningKey $key,
        int $now,
    ): TradeReceipt {
        if (! in_array($outcome, TradeReceipt::KNOWN_OUTCOMES, true)) {
            throw new RuntimeException('outcome tak dikenal: '.$outcome);
        }

        $record = $this->marketplaceRecord($orderId);

        // Kesaksian wajib terikat transaksi yang benar-benar berujung — tanpa itu,
        // dua identitas bisa mencetak reputasi tanpa pernah bertransaksi.
        if (! in_array($record->status, [OrderStatus::Received->value, OrderStatus::Disputed->value], true)) {
            throw new RuntimeException(
                'Pesanan belum berujung (received/disputed) — belum ada yang bisa disaksikan. Status: '.$record->status.'.'
            );
        }

        $orderRefHash = TradeReceipt::orderRefHash($orderId);
        if ($this->store->forOrderRef($orderRefHash, $this->selfEndpoint()) !== null) {
            throw new RuntimeException('Kamu sudah menerbitkan kesaksian untuk pesanan ini.');
        }

        $receipt = new TradeReceipt(
            networkId: DomainSeparation::NETWORK_ID,
            receiptId: (string) Str::uuid(),
            orderRefHash: $orderRefHash,
            witnessEndpointId: $this->selfEndpoint(),
            witnessSignerPubkey: $key->publicKey(),
            subjectEndpointId: OrderRecords::counterpartyOf($record),
            subjectSignerPubkey: $this->subjectPubkeyFor($record),
            role: (string) $record->role,
            outcome: $outcome,
            rating: $rating,
            // Teks ulasan TIDAK ikut objek — hanya hash. Isinya menyusul lewat mailbox.
            noteHash: $noteText === null ? null : Canonical::sha256Hex($noteText),
            completedAt: $now,
        );
        $signed = $receipt->withSignature($key->sign($receipt->signingBytes()));

        // Dogfood: penerbit tunduk verifier & gerbang yang sama dengan penerima.
        $result = $this->pipeline->ingest($signed, $now);
        if ($result->outcome === IngestOutcome::Invalid) {
            throw new RuntimeException("Kesaksian ditolak verifier lokal sendiri: {$result->reason}");
        }

        $this->messenger->send(
            $signed->subjectEndpointId, ReputationTopic::MSG_RECEIPT, $signed->receiptId,
            ['receipt' => $signed->toArray(), 'note_text' => $noteText],
        );
        $this->publishToOwnFeed($signed);

        $record->update(['receipt_issued_at' => $now]);

        return $signed;
    }

    // ---------------------------------------------------------------
    // Pihak yang dinilai
    // ---------------------------------------------------------------

    /** Akui bahwa transaksi yang disaksikan itu memang terjadi. */
    public function countersign(string $receiptId, SigningKey $key, int $now): TradeReceipt
    {
        $row = $this->store->byReceiptId($receiptId);
        if ($row === null) {
            throw new RuntimeException("Kesaksian \"{$receiptId}\" tak dikenal di node ini.");
        }

        $receipt = $row->toReceipt();

        if ($receipt->subjectSignerPubkey !== $key->publicKey()) {
            throw new RuntimeException('Kesaksian ini bukan tentangmu — hanya pihak yang dinilai yang bisa mengakuinya.');
        }

        if ($receipt->isCountersigned()) {
            return $receipt; // idempoten: pengakuan yang sama tak perlu diulang
        }

        $countersigned = $receipt->withCounterSignature($key->sign($receipt->signingBytes()));

        $this->pipeline->ingest($countersigned, $now);
        $this->messenger->send(
            $countersigned->witnessEndpointId, ReputationTopic::MSG_RECEIPT_COUNTERSIGNED,
            $countersigned->receiptId, ['receipt' => $countersigned->toArray()],
        );
        $this->publishToOwnFeed($countersigned);

        return $countersigned;
    }

    // ---------------------------------------------------------------
    // Ingest (dipanggil listener mailbox & feed)
    // ---------------------------------------------------------------

    public function ingestReceipt(array $payload, int $now): void
    {
        $raw = $payload['receipt'] ?? null;
        if (! is_array($raw)) {
            return;
        }

        try {
            $receipt = TradeReceipt::fromArray($raw);
        } catch (Throwable) {
            return;
        }

        $this->pipeline->ingest($receipt, $now);
    }

    // ---------------------------------------------------------------
    // Internal
    // ---------------------------------------------------------------

    private function marketplaceRecord(string $orderId): OrderRecord
    {
        $record = OrderRecords::find($orderId, 'buyer') ?? OrderRecords::find($orderId, 'seller');

        if ($record === null) {
            throw new RuntimeException("Pesanan {$orderId} tak ditemukan di node ini.");
        }

        if (OrderRecords::verticalOf($record) !== OrderVertical::Marketplace) {
            throw new RuntimeException('Kesaksian transaksi hanya untuk pesanan barang fisik.');
        }

        return $record;
    }

    /**
     * Kunci publik pihak yang akan diminta ikut menandatangani. Keduanya sudah ada
     * di tangan tanpa perlu tanya siapa pun: penjual tahu `buyer_signer_pubkey` dari
     * pesanan yang ia terima, pembeli tahu `seller_signer_pubkey` dari listing yang
     * ia pesan.
     */
    private function subjectPubkeyFor(OrderRecord $record): string
    {
        $request = ListingOrderRequest::fromArray($record->request_json);

        if ($record->role === 'seller') {
            return $request->buyerSignerPubkey;
        }

        $listing = $this->listings->byId($request->listingId);
        if ($listing === null) {
            throw new RuntimeException(
                'Listing pesanan ini sudah tak tersimpan — kunci penjual tak bisa dipastikan, kesaksian dibatalkan.'
            );
        }

        return $listing->sellerSignerPubkey;
    }

    /**
     * Terbit ke feed sendiri, memakai feed per-penjual M1 apa adanya. Kernel tak
     * perlu topic baru: amplop `ListingWireCodec` memang sudah ber-`kind` sejak awal
     * justru untuk objek ini.
     */
    private function publishToOwnFeed(TradeReceipt $receipt): void
    {
        try {
            $feedId = ListingTopic::feedId(DomainSeparation::NETWORK_ID, $this->selfEndpoint());
            $this->p2p->feedSubscribe($feedId);
            $this->p2p->feedAppend($feedId, ListingTopic::APP, ReputationWireCodec::encode($receipt));
        } catch (Throwable $e) {
            // Kesaksian sudah tersimpan & terkirim 1:1; gagal menyebar bukan alasan
            // membatalkannya.
            report($e);
        }
    }

    private function selfEndpoint(): string
    {
        try {
            return $this->p2p->endpointId();
        } catch (Throwable) {
            return '';
        }
    }
}
