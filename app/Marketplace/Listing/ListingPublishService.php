<?php

namespace App\Marketplace\Listing;

use App\Commerce\SigningKey;
use App\Licensing\DomainSeparation;
use App\Licensing\Store\IngestOutcome;
use App\Marketplace\Store\ListingIngestPipeline;
use App\Marketplace\Store\ListingStore;
use App\Marketplace\Store\MerchantSubscriptions;
use App\Services\P2pService;
use RuntimeException;

/**
 * Terbitkan listing ke feed penjual sendiri — pola persis `ReleasePublishService`:
 * bangun → tandatangani → **ingest lokal dulu** → subscribe + append.
 *
 * Ingest lokal bukan formalitas: penerbit tunduk pada verifier yang sama persis
 * dengan penerima, jadi listing yang akan ditolak orang lain ketahuan di mesin
 * sendiri, bukan setelah menyebar.
 *
 * `feedSubscribe()` sebelum `feedAppend()` dengan alasan yang sama seperti katalog:
 * append saja tidak membuat node ini melayani sync balik ke peer yang catch-up.
 */
final class ListingPublishService
{
    public function __construct(
        private readonly P2pService $p2p,
        private readonly ListingIngestPipeline $pipeline,
        private readonly ListingStore $store,
        private readonly MerchantSubscriptions $subscriptions,
    ) {}

    /**
     * @param  string[]  $shippingRegions
     * @param  array<int, array{blob_sha256: string, size: int, mime: string}>  $media
     */
    public function publish(
        string $listingId,
        string $title,
        string $description,
        string $category,
        string $currency,
        int $amountMinor,
        array $shippingRegions,
        ?string $shippingNote,
        array $media,
        string $stockHint,
        SigningKey $merchantKey,
        int $now,
    ): Listing {
        $endpointId = $this->p2p->endpointId();
        if ($endpointId === '') {
            throw new RuntimeException('endpoint_id node ini tak terbaca — daemon P2P belum jalan?');
        }

        return $this->sign(new Listing(
            networkId: DomainSeparation::NETWORK_ID,
            listingId: $listingId,
            sellerSignerPubkey: $merchantKey->publicKey(),
            sellerEndpointId: $endpointId,
            sellerEncryptionPubkey: $this->encryptionPubkey(),
            title: $title,
            description: $description,
            category: $category,
            currency: $currency,
            amountMinor: $amountMinor,
            shippingRegions: $shippingRegions,
            shippingNote: $shippingNote,
            media: $media,
            stockHint: $stockHint,
            status: Listing::STATUS_ACTIVE,
            listingVersion: $this->nextVersionFor($listingId),
            publishedAt: $now,
        ), $merchantKey);
    }

    /**
     * Berhenti menjual = objek BARU berstatus `retired`, bukan penghapusan —
     * peer lain tak punya cara tahu sesuatu "hilang", mereka hanya bisa menerima
     * pernyataan baru yang ditandatangani.
     */
    public function retire(string $listingId, SigningKey $merchantKey, int $now): Listing
    {
        $existing = $this->store->byId($listingId);
        if ($existing === null) {
            throw new RuntimeException("Listing \"{$listingId}\" tak dikenal di node ini.");
        }

        if ($existing->sellerSignerPubkey !== $merchantKey->publicKey()) {
            throw new RuntimeException('Listing ini diterbitkan key lain — hanya penerbitnya yang bisa menariknya.');
        }

        return $this->sign(new Listing(
            networkId: $existing->networkId,
            listingId: $existing->listingId,
            sellerSignerPubkey: $existing->sellerSignerPubkey,
            sellerEndpointId: $existing->sellerEndpointId,
            sellerEncryptionPubkey: $existing->sellerEncryptionPubkey,
            title: $existing->title,
            description: $existing->description,
            category: $existing->category,
            currency: $existing->currency,
            amountMinor: $existing->amountMinor,
            shippingRegions: $existing->shippingRegions,
            shippingNote: $existing->shippingNote,
            media: $existing->media,
            stockHint: Listing::STOCK_OUT,
            status: Listing::STATUS_RETIRED,
            listingVersion: $existing->listingVersion + 1,
            publishedAt: $now,
        ), $merchantKey);
    }

    private function sign(Listing $unsigned, SigningKey $merchantKey): Listing
    {
        $signed = $unsigned->withSignature($merchantKey->sign($unsigned->signingBytes()));

        // Penerbit WAJIB mengikuti dirinya sendiri, kalau tidak ingest lokal
        // menolaknya lewat gerbang "penjual tidak diikuti" — dan node ini tak akan
        // punya salinan barang yang ia jual sendiri.
        if (! $this->subscriptions->isFollowing($signed->sellerEndpointId)) {
            $this->subscriptions->follow($signed->sellerEndpointId, 'diri sendiri (penerbit)', $signed->publishedAt);
        }

        $result = $this->pipeline->ingest($signed, $signed->publishedAt);
        if ($result->outcome === IngestOutcome::Invalid) {
            throw new RuntimeException("Listing ditolak verifier lokal sendiri: {$result->reason}");
        }

        $feedId = ListingTopic::feedId($signed->networkId, $signed->sellerEndpointId);
        $this->p2p->feedSubscribe($feedId);
        $this->p2p->feedAppend($feedId, ListingTopic::APP, ListingWireCodec::encode($signed));

        return $signed;
    }

    private function nextVersionFor(string $listingId): int
    {
        return ($this->store->byId($listingId)?->listingVersion ?? 0) + 1;
    }

    /**
     * X25519 pubkey mailbox node ini — dibaca dari kontak diri sendiri kalau ada.
     * Kosong berarti pembeli tetap bisa mengirim order (mailbox kernel yang
     * mengurus kunci), field ini murni petunjuk.
     */
    private function encryptionPubkey(): string
    {
        return (string) (collect($this->p2p->listContacts())
            ->firstWhere('endpoint_id', $this->p2p->endpointId())['enc_pubkey'] ?? '');
    }
}
