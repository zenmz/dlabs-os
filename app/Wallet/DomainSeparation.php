<?php

namespace App\Wallet;

use App\Support\Canonical;

/**
 * Domain-separation tag & kosakata `object_type` untuk DWallet (ledger
 * kepemilikan logam fisik). WAJIB dipakai setiap struct signed di `app/Wallet` —
 * lihat docs/10-planning/70-dwallet/05-design-invariants.md §6 dan
 * 12-wallet-creation.md §Pembentukan identifier.
 *
 * TAG ini **sengaja berbeda** dari `App\Licensing\DomainSeparation::TAG`
 * (DMarket). Keduanya memakai primitif encoding yang sama
 * ({@see Canonical}) tapi tidak pernah berbagi tag maupun kunci:
 * root of trust DWallet dan DMarket adalah dua ceremony terpisah
 * (docs/ADR.md ADR-305/ADR-411). Konsekuensi
 * praktisnya diuji langsung — signature DWallet harus GAGAL diverifikasi sebagai
 * objek DMarket dan sebaliknya (`tests/Unit/Wallet/CrossDomainRejectionTest`).
 */
final class DomainSeparation
{
    /**
     * Byte yang ditandatangani WAJIB "{TAG}{object_type}\0{canonical_payload_hash}".
     */
    public const string TAG = "DLABSOS-DWALLET-V1\0";

    /**
     * Tag khusus derivasi `account_id` — bukan signature, melainkan komitmen:
     * `account_id = sha256(ACCOUNT_ID_TAG || wallet_master_pubkey)`.
     *
     * Relasi ini **dicek selamanya**, tidak pernah dilonggarkan untuk recovery
     * maupun warisan (12-wallet-creation.md §Pembentukan identifier) — karena
     * itulah pewarisan memakai akun baru + pindah saldo, bukan mengoper akun
     * almarhum.
     */
    public const string ACCOUNT_ID_TAG = 'dlabsos-dwallet-account-v1';

    public const string NETWORK_ID = 'dlabsos-dwallet-production-v1';

    public const string OBJECT_POOL_GENESIS = 'pool-genesis';

    public const string OBJECT_MEMBERSHIP_CERT = 'membership-cert';

    public const string OBJECT_WALLET_BINDING_CERT = 'wallet-binding-cert';

    public const string OBJECT_TRANSACTION_INTENT = 'transaction-intent';

    public const string OBJECT_LEDGER_TRANSACTION = 'ledger-transaction';

    public const string OBJECT_POOL_BLOCK = 'pool-block';

    public const string OBJECT_RESERVE_LOT_ATTESTATION = 'reserve-lot-attestation';

    public const string OBJECT_RESERVE_ALLOCATION = 'reserve-allocation';

    public const string OBJECT_MINT_AUTHORIZATION = 'mint-authorization';

    public const string OBJECT_WALLET_REGISTRATION_REQUEST = 'wallet-registration-request';

    public const string OBJECT_WALLET_ACTIVATION_RECEIPT = 'wallet-activation-receipt';

    public const string OBJECT_RECOVERY_POLICY = 'recovery-policy';

    public const string OBJECT_SECOND_FACTOR_DEVICE = 'second-factor-device';

    public const string OBJECT_SECOND_FACTOR_SIGNATURE = 'second-factor-signature';

    public const string OBJECT_HOLDER_NOTICE_CHANNEL = 'holder-notice-channel';

    public const string OBJECT_HOLDER_FREEZE_REQUEST = 'holder-freeze-request';

    public const string OBJECT_MEMBERSHIP_REQUEST = 'membership-request';

    public const string OBJECT_MEMBER_ENDORSEMENT = 'member-endorsement';

    /**
     * Amplop kunci directory per epoch (F3). Objek ini SIGNED tapi isinya
     * sendiri sudah tersegel: yang ditandatangani issuer adalah daftar amplop
     * `crypto_box_seal` per member, bukan kuncinya. Signature menjawab "siapa
     * yang menerbitkan epoch ini", segel menjawab "siapa yang boleh membukanya"
     * — dua pertanyaan berbeda, jadi dua mekanisme.
     */
    public const string OBJECT_DIRECTORY_KEY_EPOCH = 'directory-key-epoch';

    public const string OBJECT_POOL_CHECKPOINT = 'pool-checkpoint';

    public const string OBJECT_SETTLEMENT_COMMIT = 'settlement-commit';

    /**
     * Dicadangkan, belum punya struct mandiri: `finality_cert` untuk sementara
     * hidup sebagai payload bersarang di `PoolCheckpoint` (F0). Signing bytes
     * mandirinya — apa persisnya yang ditandatangani quorum finality-monitor —
     * ditetapkan di F6 bersama `FinalityMonitorQuorumCert`, bukan ditebak
     * sekarang.
     */
    public const string OBJECT_FINALITY_CERT = 'finality-cert';

    /** Kosakata schema_version tunggal F0 — kenaikan versi = breaking. */
    public const int SCHEMA_VERSION = 1;
}
