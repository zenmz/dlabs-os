<?php

namespace App\Licensing;

/**
 * Kosakata capability kanonik (10-trust-chain.md). Enum TERTUTUP — cert
 * apa pun WAJIB hanya membawa string dari sini, verifier menolak string
 * tak dikenal (fail-closed, lihat 15-threat-model.md).
 *
 * `reseller.revoke.cascade` mode `all` SENGAJA tidak dapat digunakan
 * lewat cert delegation — hanya sah lewat threshold root signature
 * langsung (lihat CascadeRevoke + ChainVerifier).
 */
enum Capability: string
{
    case LicenseIssue = 'license.issue';
    case LicenseRenew = 'license.renew';
    case LicenseMigrate = 'license.migrate';
    case LicenseRevoke = 'license.revoke';
    case LicenseRevokeAny = 'license.revoke.any';
    case CatalogPublish = 'catalog.publish';
    case ResellerIssue = 'reseller.issue';
    case ResellerTopup = 'reseller.topup';
    case ResellerRevoke = 'reseller.revoke';
    case ResellerRevokeCascade = 'reseller.revoke.cascade';
    case PackageRelease = 'package.release';
}
