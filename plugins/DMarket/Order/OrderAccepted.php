<?php

namespace App\Plugins\DMarket\Order;

use App\Licensing\DomainSeparation;
use App\Licensing\SignedStruct;

/** Wire object #2 order protocol — seller (operational-admin/reseller) menerima order + kirim instruksi pembayaran (opaque, dalam mailbox terenkripsi). */
final readonly class OrderAccepted extends SignedStruct
{
    public function __construct(
        public string $networkId,
        public string $orderId,
        public string $acceptedOfferHash,
        public int $amountMinor,
        public string $currency,
        public int $paymentDeadline,
        public string $paymentInstructions,
        public string $signature = '',
        public int $schemaVersion = DomainSeparation::SCHEMA_VERSION,
    ) {}

    public function objectType(): string
    {
        return DomainSeparation::OBJECT_ORDER_ACCEPTED;
    }

    public function payload(): array
    {
        return [
            'schema_version' => $this->schemaVersion,
            'network_id' => $this->networkId,
            'order_id' => $this->orderId,
            'accepted_offer_hash' => $this->acceptedOfferHash,
            'amount_minor' => $this->amountMinor,
            'currency' => $this->currency,
            'payment_deadline' => $this->paymentDeadline,
            'payment_instructions' => $this->paymentInstructions,
        ];
    }

    public function withSignature(string $signature): self
    {
        return new self(
            $this->networkId, $this->orderId, $this->acceptedOfferHash, $this->amountMinor,
            $this->currency, $this->paymentDeadline, $this->paymentInstructions,
            $signature, $this->schemaVersion,
        );
    }

    public function toArray(): array
    {
        return [...$this->payload(), 'signature' => $this->signature];
    }

    public static function fromArray(array $data): self
    {
        return new self(
            networkId: $data['network_id'],
            orderId: $data['order_id'],
            acceptedOfferHash: $data['accepted_offer_hash'],
            amountMinor: $data['amount_minor'],
            currency: $data['currency'],
            paymentDeadline: $data['payment_deadline'],
            paymentInstructions: $data['payment_instructions'],
            signature: $data['signature'],
            schemaVersion: $data['schema_version'],
        );
    }
}
