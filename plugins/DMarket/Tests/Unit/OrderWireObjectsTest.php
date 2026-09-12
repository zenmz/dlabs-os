<?php

namespace App\Plugins\DMarket\Tests\Unit;

use App\Commerce\Order\BuyerReplyAddress;
use App\Licensing\Canonical;
use App\Plugins\DMarket\Order\OrderAccepted;
use App\Plugins\DMarket\Order\OrderApproved;
use App\Plugins\DMarket\Order\OrderRequest;
use App\Plugins\DMarket\Order\PaymentReported;
use Tests\TestCase;

/** Round-trip signing + toArray()/fromArray() tiap wire object order protocol (Fase 6B). */
class OrderWireObjectsTest extends TestCase
{
    private function seedHex(int $n): string
    {
        return str_pad(dechex($n), 64, '0', STR_PAD_LEFT);
    }

    public function test_order_request_sign_verify_round_trip(): void
    {
        $keypair = Canonical::keypairFromSeed($this->seedHex(1));

        $request = new OrderRequest(
            networkId: 'dlabsos-production-v1',
            orderId: 'order-1',
            offerHash: str_repeat('aa', 32),
            sellerEndpointId: 'seller-endpoint',
            signerEndpointBindingHash: null,
            buyerNodePubkey: $keypair['public_hex'],
            requestedProductId: 'plugin:foo',
            requestedKind: 'lifetime',
            requestedTermDays: null,
            acceptedTermsHash: str_repeat('bb', 32),
            buyerReplyAddress: new BuyerReplyAddress('buyer-endpoint', str_repeat('cc', 32), 5000),
            buyerNote: null,
            createdAt: 1000,
            nonce: 'nonce-1',
        );

        $signed = $request->withSignature(Canonical::sign($request->signingBytes(), $this->seedHex(1)));

        $this->assertTrue($signed->signatureValidFor($signed->signature, $keypair['public_hex']));

        $roundTrip = OrderRequest::fromArray($signed->toArray());
        $this->assertEquals($signed->payload(), $roundTrip->payload());
        $this->assertSame($signed->signature, $roundTrip->signature);
        $this->assertTrue($roundTrip->signatureValidFor($roundTrip->signature, $keypair['public_hex']));
    }

    public function test_order_request_tolak_signature_dipalsukan(): void
    {
        $keypair = Canonical::keypairFromSeed($this->seedHex(1));
        $otherKeypair = Canonical::keypairFromSeed($this->seedHex(2));

        $request = new OrderRequest(
            'dlabsos-production-v1', 'order-1', str_repeat('aa', 32), 'seller-endpoint', null,
            $keypair['public_hex'], 'plugin:foo', 'lifetime', null, str_repeat('bb', 32),
            new BuyerReplyAddress('buyer-endpoint', str_repeat('cc', 32), 5000), null, 1000, 'nonce-1',
        );
        $signed = $request->withSignature(Canonical::sign($request->signingBytes(), $this->seedHex(1)));

        $this->assertFalse($signed->signatureValidFor($signed->signature, $otherKeypair['public_hex']));
    }

    public function test_order_accepted_round_trip(): void
    {
        $keypair = Canonical::keypairFromSeed($this->seedHex(3));
        $accepted = new OrderAccepted('dlabsos-production-v1', 'order-1', str_repeat('aa', 32), 10000, 'idr', 2000, 'transfer ke bank X');
        $signed = $accepted->withSignature(Canonical::sign($accepted->signingBytes(), $this->seedHex(3)));

        $roundTrip = OrderAccepted::fromArray($signed->toArray());
        $this->assertEquals($signed->payload(), $roundTrip->payload());
        $this->assertTrue($roundTrip->signatureValidFor($roundTrip->signature, $keypair['public_hex']));
    }

    public function test_payment_reported_round_trip(): void
    {
        $keypair = Canonical::keypairFromSeed($this->seedHex(4));
        $reported = new PaymentReported('dlabsos-production-v1', 'order-1', 'trx-123', 1500, 10000, null);
        $signed = $reported->withSignature(Canonical::sign($reported->signingBytes(), $this->seedHex(4)));

        $roundTrip = PaymentReported::fromArray($signed->toArray());
        $this->assertEquals($signed->payload(), $roundTrip->payload());
        $this->assertTrue($roundTrip->signatureValidFor($roundTrip->signature, $keypair['public_hex']));
    }

    public function test_order_approved_round_trip(): void
    {
        $keypair = Canonical::keypairFromSeed($this->seedHex(5));
        $approved = new OrderApproved('dlabsos-production-v1', 'order-1', 'approval-1', 'license-1', str_repeat('dd', 32), 2500);
        $signed = $approved->withSignature(Canonical::sign($approved->signingBytes(), $this->seedHex(5)));

        $roundTrip = OrderApproved::fromArray($signed->toArray());
        $this->assertEquals($signed->payload(), $roundTrip->payload());
        $this->assertTrue($roundTrip->signatureValidFor($roundTrip->signature, $keypair['public_hex']));
    }
}
