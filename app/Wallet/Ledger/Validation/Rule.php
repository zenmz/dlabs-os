<?php

namespace App\Wallet\Ledger\Validation;

/**
 * Aturan validasi minimum node (30-asset-chain-schema.md §Validasi minimum node).
 *
 * Bernomor karena dokumen menomorinya, dan nomor itu dipakai di seluruh klaster
 * untuk merujuk aturan tertentu ("#14 menolak block over-cap"). Menyimpan
 * nomornya di enum membuat pesan penolakan bisa menyebut aturan yang sama
 * dengan yang dibaca orang di dokumen — bukan kalimat parafrase yang harus
 * dicocokkan sendiri.
 *
 * #14–#19 belum ada di sini: keempatnya milik pool ber-bond, suksesi, dan bond
 * settlement operator (F6/F9), dan menuliskannya sebagai `NotEnforced` sekarang
 * akan mencampur "belum ditegakkan padahal fase ini seharusnya" dengan "memang
 * bukan urusan fase ini".
 */
enum Rule: string
{
    case SchemaSupported = 'rule_01_schema_supported';
    case SignerCertValid = 'rule_02_signer_cert_valid';
    case SequencePrevContinuous = 'rule_03_sequence_prev_continuous';
    case BlockHashSignature = 'rule_04_block_hash_signature';
    case DebitAuthorized = 'rule_05_debit_authorized';
    case MemberBindingActive = 'rule_06_member_binding_active';
    case RecipientResolvable = 'rule_07_recipient_resolvable';
    case AccountSeqContinuous = 'rule_08_account_seq_continuous';
    case DebitEqualsCredit = 'rule_09_debit_equals_credit';
    case ReserveEffectValid = 'rule_10_reserve_effect_valid';
    case PolicyAndFeeChannel = 'rule_11_policy_and_fee_channel';
    case NoDuplicateIds = 'rule_12_no_duplicate_ids';
    case IssuerLeaderLease = 'rule_13_issuer_leader_lease';

    public function number(): int
    {
        return (int) substr($this->value, 5, 2);
    }

    public function description(): string
    {
        return match ($this) {
            self::SchemaSupported => 'schema/version didukung',
            self::SignerCertValid => 'certificate dan status signer valid pada epoch',
            self::SequencePrevContinuous => 'sequence/prev kontinu',
            self::BlockHashSignature => 'block hash dan signature valid',
            self::DebitAuthorized => 'setiap debit punya holder intent yang sah atau recovery authority',
            self::MemberBindingActive => 'member dan wallet binding active pada sequence transaksi',
            self::RecipientResolvable => 'recipient account dapat di-resolve ke member yang dikenal',
            self::AccountSeqContinuous => 'account sequence kontinu',
            self::DebitEqualsCredit => 'debit = credit untuk transfer',
            self::ReserveEffectValid => 'reserve effect valid untuk mint/redeem',
            self::PolicyAndFeeChannel => 'policy hash tersedia; fee gram XOR fee fiat (exactly-one)',
            self::NoDuplicateIds => 'tidak ada duplicate intent_id/tx_id',
            self::IssuerLeaderLease => 'issuer_signature cocok active_leader_id dan lease belum lewat',
        };
    }
}
