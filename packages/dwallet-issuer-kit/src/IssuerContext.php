<?php

namespace DLabs\DWalletIssuerKit;

use App\Services\P2pService;
use App\Wallet\Store\Views\SqliteTrustDirectoryView;
use DLabs\DWalletIssuerKit\Issuance\MembershipIssuanceService;
use DLabs\DWalletIssuerKit\Transport\PoolPublisher;
use DLabs\DWalletIssuerKit\Transport\PoolSyncService;
use RuntimeException;

/**
 * Merakit perkakas penerbit dari `config/dwallet.php` — satu tempat, supaya
 * tiap command tidak memilih sendiri seed/pool/issuer id yang sedikit berbeda.
 *
 * Seed issuer dibaca di sini dan **hanya di sini**. Node yang tidak memilikinya
 * gagal keras saat mencoba menerbitkan, bukan menerbitkan dengan kunci kosong
 * lalu menghasilkan signature yang tak pernah bisa diverifikasi siapa pun.
 */
final class IssuerContext
{
    public function poolId(): string
    {
        return (string) config('dwallet.pool_id');
    }

    public function issuerId(): string
    {
        return (string) config('dwallet.issuer_id');
    }

    public function seedHex(): string
    {
        $seed = config('dwallet.issuer_seed');

        if (! is_string($seed) || $seed === '') {
            throw new RuntimeException('DWALLET_ISSUER_SEED belum diisi — node ini bukan penerbit pool.');
        }

        return $seed;
    }

    public function publisher(): PoolPublisher
    {
        return new PoolPublisher(app(P2pService::class), $this->poolId(), $this->issuerId(), $this->seedHex());
    }

    public function sync(): PoolSyncService
    {
        return new PoolSyncService($this->publisher(), $this->issuerId());
    }

    public function membership(): MembershipIssuanceService
    {
        return new MembershipIssuanceService(
            new SqliteTrustDirectoryView,
            $this->poolId(),
            $this->issuerId(),
            $this->seedHex(),
            (int) config('dwallet.minimum_endorsements'),
        );
    }
}
