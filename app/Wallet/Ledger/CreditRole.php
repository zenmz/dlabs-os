<?php

namespace App\Wallet\Ledger;

/**
 * Role baris credit logam (30-asset-chain-schema.md §Canonical transaction).
 *
 * `asset_network_fee` — fee DLabs gram-native — sengaja jadi role biasa di
 * `credits`, bukan mekanisme terpisah: dengan begitu ia tunduk penuh pada
 * persamaan konservasi #5 dan tak pernah bisa jadi celah pencetakan logam.
 */
enum CreditRole: string
{
    case Recipient = 'recipient';
    case IssuerFee = 'issuer_fee';
    case CustodianFee = 'custodian_fee';
    case AssetNetworkFee = 'asset_network_fee';
    case RoundingResidual = 'rounding_residual';
}
